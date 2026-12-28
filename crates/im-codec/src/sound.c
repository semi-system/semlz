// Reads a recording that lies in memory as a whole. The bytes come from strangers: everything about
// them is checked by FFmpeg, and how much comes out is limited here.

#include "source.h"

#include <stdlib.h>

#include <libavcodec/avcodec.h>
#include <libavutil/channel_layout.h>
#include <libswresample/swresample.h>

typedef struct {
    float *samples;
    size_t count;
    size_t room;
    size_t most;
    // What the mixer was made for. It would read past the end of a frame with fewer channels.
    AVChannelLayout layout;
    int format;
    int rate;
} Sink;

// Returns less than 0 when no more is wanted or possible.
static int keep(Sink *sink, SwrContext *mixer, const AVFrame *frame)
{
    const int expected = swr_get_out_samples(mixer, frame ? frame->nb_samples : 0);
    if (expected <= 0)
        return expected;
    if (sink->room - sink->count < (size_t)expected) {
        const size_t room = sink->room * 2 + (size_t)expected;
        float *larger = realloc(sink->samples, room * sizeof *larger);
        if (!larger)
            return AVERROR(ENOMEM);
        sink->samples = larger;
        sink->room = room;
    }
    uint8_t *out = (uint8_t *)(sink->samples + sink->count);
    const uint8_t **in = frame ? (const uint8_t **)frame->extended_data : NULL;
    const int written = swr_convert(mixer, &out, expected, in, frame ? frame->nb_samples : 0);
    if (written < 0)
        return written;
    sink->count += (size_t)written;
    return sink->count >= sink->most ? AVERROR_EOF : 0;
}

// Takes everything that the decoder has ready.
static int drain(AVCodecContext *decoder, AVFrame *frame, SwrContext **mixer, Sink *sink)
{
    for (;;) {
        const int result = avcodec_receive_frame(decoder, frame);
        if (result == AVERROR(EAGAIN) || result == AVERROR_EOF)
            return 0;
        if (result < 0)
            return 0; // Damaged: go on with the next part.
        if (!*mixer) {
            const AVChannelLayout mono = AV_CHANNEL_LAYOUT_MONO;
            if (frame->sample_rate <= 0
                || swr_alloc_set_opts2(mixer, &mono, AV_SAMPLE_FMT_FLT, frame->sample_rate, &frame->ch_layout,
                                       frame->format, frame->sample_rate, 0, NULL) < 0
                || swr_init(*mixer) < 0 || av_channel_layout_copy(&sink->layout, &frame->ch_layout) < 0) {
                swr_free(mixer);
                return AVERROR_INVALIDDATA;
            }
            sink->format = frame->format;
            sink->rate = frame->sample_rate;
        }
        const int same = frame->sample_rate == sink->rate && frame->format == sink->format
            && av_channel_layout_compare(&frame->ch_layout, &sink->layout) == 0;
        const int kept = same ? keep(sink, *mixer, frame) : AVERROR_EOF;
        av_frame_unref(frame);
        if (kept < 0)
            return kept;
    }
}

// Writes the first sound in `bytes` to `*samples`, one channel between -1 and 1, at most about `most`
// samples. Returns their number, or 0 if nothing can be heard. To be freed with `im_sound_free`.
size_t im_sound_decode(const uint8_t *bytes, size_t size, size_t most, float **samples, int *rate)
{
    *samples = NULL;
    *rate = 0;

    Source source;
    Sink sink = {.most = most};
    AVFormatContext *file = im_source_of_bytes(&source, bytes, size);
    AVCodecContext *decoder = NULL;
    AVPacket *packet = av_packet_alloc();
    AVFrame *frame = av_frame_alloc();
    SwrContext *mixer = NULL;
    const AVCodec *codec = NULL;
    int stream = -1;

    if (!file || !packet || !frame)
        goto end;
    stream = av_find_best_stream(file, AVMEDIA_TYPE_AUDIO, -1, -1, &codec, 0);
    if (stream < 0 || !codec)
        goto end;
    decoder = avcodec_alloc_context3(codec);
    if (!decoder || avcodec_parameters_to_context(decoder, file->streams[stream]->codecpar) < 0
        || avcodec_open2(decoder, codec, NULL) < 0)
        goto end;

    int state = 0;
    while (state >= 0 && av_read_frame(file, packet) >= 0) {
        if (packet->stream_index == stream && avcodec_send_packet(decoder, packet) >= 0)
            state = drain(decoder, frame, &mixer, &sink);
        av_packet_unref(packet);
    }
    if (state >= 0) {
        avcodec_send_packet(decoder, NULL);
        drain(decoder, frame, &mixer, &sink);
    }

end:
    swr_free(&mixer);
    av_frame_free(&frame);
    av_packet_free(&packet);
    avcodec_free_context(&decoder);
    im_source_close(file);
    av_channel_layout_uninit(&sink.layout);
    if (sink.count == 0 || sink.rate <= 0) {
        free(sink.samples);
        return 0;
    }
    *samples = sink.samples;
    *rate = sink.rate;
    return sink.count;
}

void im_sound_free(float *samples)
{
    free(samples);
}
