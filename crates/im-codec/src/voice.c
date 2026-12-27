// Turns speech into what the service calls a voice message: AAC, 16 kHz, one channel, bare (ADTS).

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/channel_layout.h>
#include <libavutil/mathematics.h>
#include <libswresample/swresample.h>

enum { RATE = 16000, BIT_RATE = 32000 };

// Writes `samples` at `rate` as 16 kHz floats. Returns their number, or 0.
static int to_speech(const int16_t *samples, int count, int rate, float **speech)
{
    const AVChannelLayout mono = AV_CHANNEL_LAYOUT_MONO;
    SwrContext *mixer = NULL;
    int written = 0;
    const int64_t room = av_rescale_rnd(count, RATE, rate, AV_ROUND_UP) + 1024;
    *speech = room <= INT32_MAX / 4 ? malloc((size_t)room * sizeof **speech) : NULL;
    if (*speech
        && swr_alloc_set_opts2(&mixer, &mono, AV_SAMPLE_FMT_FLTP, RATE, &mono, AV_SAMPLE_FMT_S16, rate, 0, NULL) >= 0
        && swr_init(mixer) >= 0) {
        const uint8_t *in = (const uint8_t *)samples;
        uint8_t *out = (uint8_t *)*speech;
        written = swr_convert(mixer, &out, (int)room, &in, count);
        if (written >= 0) {
            out = (uint8_t *)(*speech + written);
            const int rest = swr_convert(mixer, &out, (int)room - written, NULL, 0);
            written = rest < 0 ? 0 : written + rest;
        } else {
            written = 0;
        }
    }
    swr_free(&mixer);
    return written;
}

static int write_ready(AVCodecContext *encoder, AVFormatContext *file, AVPacket *packet)
{
    for (;;) {
        const int result = avcodec_receive_packet(encoder, packet);
        if (result == AVERROR(EAGAIN) || result == AVERROR_EOF)
            return 0;
        if (result < 0)
            return result;
        const int written = av_write_frame(file, packet);
        av_packet_unref(packet);
        if (written < 0)
            return written;
    }
}

static int encode(AVCodecContext *encoder, AVFormatContext *file, AVPacket *packet, AVFrame *frame,
                  const float *speech, int count)
{
    for (int from = 0; from < count; from += encoder->frame_size) {
        const int left = count - from;
        frame->nb_samples = left < encoder->frame_size ? left : encoder->frame_size;
        frame->format = AV_SAMPLE_FMT_FLTP;
        frame->sample_rate = RATE;
        frame->pts = from;
        int result = av_channel_layout_copy(&frame->ch_layout, &encoder->ch_layout);
        if (result >= 0)
            result = av_frame_get_buffer(frame, 0);
        if (result >= 0) {
            memcpy(frame->data[0], speech + from, (size_t)frame->nb_samples * sizeof *speech);
            result = avcodec_send_frame(encoder, frame);
        }
        av_frame_unref(frame);
        if (result < 0 || (result = write_ready(encoder, file, packet)) < 0)
            return result;
    }
    const int ended = avcodec_send_frame(encoder, NULL);
    return ended < 0 ? ended : write_ready(encoder, file, packet);
}

// Writes the recording to `*bytes` and returns their number, or 0. To be freed with `im_voice_free`.
size_t im_voice_encode(const int16_t *samples, size_t count, int rate, uint8_t **bytes)
{
    *bytes = NULL;
    if (!samples || count == 0 || count > INT32_MAX / 4 || rate < 1000 || rate > 768000)
        return 0;
    av_log_set_level(AV_LOG_QUIET);

    float *speech = NULL;
    const int length = to_speech(samples, (int)count, rate, &speech);
    const AVCodec *codec = avcodec_find_encoder(AV_CODEC_ID_AAC);
    AVCodecContext *encoder = codec ? avcodec_alloc_context3(codec) : NULL;
    AVPacket *packet = av_packet_alloc();
    AVFrame *frame = av_frame_alloc();
    AVFormatContext *file = NULL;
    AVStream *stream = NULL;
    int size = 0;
    int good = 0;

    if (length <= 0 || !encoder || !packet || !frame
        || avformat_alloc_output_context2(&file, NULL, "adts", NULL) < 0)
        goto end;
    encoder->sample_rate = RATE;
    encoder->sample_fmt = AV_SAMPLE_FMT_FLTP;
    encoder->bit_rate = BIT_RATE;
    encoder->time_base = (AVRational){1, RATE};
    encoder->ch_layout = (AVChannelLayout)AV_CHANNEL_LAYOUT_MONO;
    stream = avformat_new_stream(file, NULL);
    if (!stream || avcodec_open2(encoder, codec, NULL) < 0
        || avcodec_parameters_from_context(stream->codecpar, encoder) < 0 || avio_open_dyn_buf(&file->pb) < 0)
        goto end;
    stream->time_base = encoder->time_base;
    good = avformat_write_header(file, NULL) >= 0 && encode(encoder, file, packet, frame, speech, length) >= 0
        && av_write_trailer(file) >= 0;

end:
    if (file && file->pb)
        size = avio_close_dyn_buf(file->pb, bytes);
    if (file) {
        file->pb = NULL;
        avformat_free_context(file);
    }
    av_frame_free(&frame);
    av_packet_free(&packet);
    avcodec_free_context(&encoder);
    free(speech);
    if (!good || size <= 0) {
        av_freep(bytes);
        return 0;
    }
    return (size_t)size;
}

void im_voice_free(uint8_t *bytes)
{
    av_free(bytes);
}
