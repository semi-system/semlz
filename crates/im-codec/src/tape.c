// Records a call into an MPEG-4 file: speech at 16 kHz in one channel as AAC, and pictures that are H.264 already.

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/channel_layout.h>
#include <libavutil/mem.h>

enum { RATE = 16000, BIT_RATE = 32000, BUFFER = 1 << 16 };

// Where the file is written. Both return a negative number after a failure.
typedef int (*Write)(void *, const uint8_t *, int);
typedef int64_t (*Seek)(void *, int64_t);

typedef struct ImTape {
    AVCodecContext *encoder;
    AVFormatContext *file;
    AVIOContext *way;
    AVPacket *packet;
    AVFrame *frame;
    void *with;
    Write write;
    Seek seek;
    // What does not fill a frame yet.
    int filled;
    int64_t written;
    int64_t last_picture_ms;
    int has_failed;
} ImTape;

static int write_in(void *tape, const uint8_t *bytes, int size)
{
    const ImTape *self = tape;
    return self->write(self->with, bytes, size) < 0 ? AVERROR(EIO) : size;
}

static int64_t seek_in(void *tape, int64_t to, int whence)
{
    const ImTape *self = tape;
    // The file itself never asks for anything but a place counted from the beginning.
    return whence == SEEK_SET ? self->seek(self->with, to) : AVERROR(ENOSYS);
}

static void forget(ImTape *tape)
{
    if (tape->file) {
        tape->file->pb = NULL;
        avformat_free_context(tape->file);
    }
    if (tape->way)
        av_freep(&tape->way->buffer);
    avio_context_free(&tape->way);
    av_frame_free(&tape->frame);
    av_packet_free(&tape->packet);
    avcodec_free_context(&tape->encoder);
    free(tape);
}

static int save(ImTape *tape)
{
    for (;;) {
        const int result = avcodec_receive_packet(tape->encoder, tape->packet);
        if (result == AVERROR(EAGAIN) || result == AVERROR_EOF)
            return 0;
        if (result < 0)
            return result;
        tape->packet->stream_index = 0;
        av_packet_rescale_ts(tape->packet, tape->encoder->time_base, tape->file->streams[0]->time_base);
        // Takes the packet, and puts sound and pictures into order.
        const int written = av_interleaved_write_frame(tape->file, tape->packet);
        if (written < 0)
            return written;
    }
}

static int encode(ImTape *tape)
{
    if (!tape->filled)
        return 0;
    tape->frame->nb_samples = tape->filled;
    tape->frame->pts = tape->written;
    tape->written += tape->filled;
    tape->filled = 0;
    int result = avcodec_send_frame(tape->encoder, tape->frame);
    if (result >= 0)
        result = save(tape);
    // The encoder may still hold what is in it.
    tape->frame->nb_samples = tape->encoder->frame_size;
    const int fresh = av_frame_make_writable(tape->frame);
    return result < 0 ? result : fresh;
}

// The parameters that stand before a whole picture in the form of Annex B, which is where they end.
static int before_picture(const uint8_t *bytes, int size)
{
    for (int at = 0; at + 4 < size; ++at) {
        if (bytes[at] == 0 && bytes[at + 1] == 0 && bytes[at + 2] == 1) {
            const int kind = bytes[at + 3] & 0x1F;
            if (kind != 7 && kind != 8 && kind != 9)
                return at > 0 && bytes[at - 1] == 0 ? at - 1 : at;
            at += 3;
        }
    }
    return 0;
}

// With pictures if `first` is a whole one of this size, or else only with sound.
ImTape *im_tape_open(Write write, Seek seek, void *with, const uint8_t *first, int size, int width, int height)
{
    av_log_set_level(AV_LOG_QUIET);
    ImTape *tape = calloc(1, sizeof *tape);
    if (!tape)
        return NULL;
    tape->with = with;
    tape->write = write;
    tape->seek = seek;
    tape->last_picture_ms = -1;
    const AVCodec *codec = avcodec_find_encoder(AV_CODEC_ID_AAC);
    AVStream *sound = NULL;
    uint8_t *buffer = av_malloc(BUFFER);
    tape->encoder = codec ? avcodec_alloc_context3(codec) : NULL;
    tape->packet = av_packet_alloc();
    tape->frame = av_frame_alloc();
    tape->way = buffer ? avio_alloc_context(buffer, BUFFER, 1, tape, NULL, write_in, seek_in) : NULL;
    if (!tape->way)
        av_free(buffer);
    if (!tape->way || !tape->encoder || !tape->packet || !tape->frame
        || avformat_alloc_output_context2(&tape->file, NULL, "ipod", NULL) < 0)
        goto failed;
    tape->encoder->sample_rate = RATE;
    tape->encoder->sample_fmt = AV_SAMPLE_FMT_FLTP;
    tape->encoder->bit_rate = BIT_RATE;
    tape->encoder->time_base = (AVRational){1, RATE};
    tape->encoder->ch_layout = (AVChannelLayout)AV_CHANNEL_LAYOUT_MONO;
    // This kind of file says once what is in it, and not in every packet.
    tape->encoder->flags |= AV_CODEC_FLAG_GLOBAL_HEADER;
    sound = avformat_new_stream(tape->file, NULL);
    if (!sound || avcodec_open2(tape->encoder, codec, NULL) < 0
        || avcodec_parameters_from_context(sound->codecpar, tape->encoder) < 0)
        goto failed;
    sound->time_base = tape->encoder->time_base;
    if (first) {
        const int length = before_picture(first, size);
        AVStream *pictures = avformat_new_stream(tape->file, NULL);
        if (!pictures || length <= 0)
            goto failed;
        AVCodecParameters *kind = pictures->codecpar;
        kind->codec_type = AVMEDIA_TYPE_VIDEO;
        kind->codec_id = AV_CODEC_ID_H264;
        kind->width = width;
        kind->height = height;
        kind->extradata = av_mallocz((size_t)length + AV_INPUT_BUFFER_PADDING_SIZE);
        if (!kind->extradata)
            goto failed;
        memcpy(kind->extradata, first, (size_t)length);
        kind->extradata_size = length;
        pictures->time_base = (AVRational){1, 90000};
    }
    tape->frame->format = AV_SAMPLE_FMT_FLTP;
    tape->frame->sample_rate = RATE;
    tape->frame->nb_samples = tape->encoder->frame_size;
    tape->file->pb = tape->way;
    tape->file->flags |= AVFMT_FLAG_CUSTOM_IO;
    if (av_channel_layout_copy(&tape->frame->ch_layout, &tape->encoder->ch_layout) < 0
        || av_frame_get_buffer(tape->frame, 0) < 0 || avformat_write_header(tape->file, NULL) < 0)
        goto failed;
    return tape;

failed:
    forget(tape);
    return NULL;
}

// Both return whether it was taken. After a failure nothing more is.
int im_tape_say(ImTape *tape, const float *samples, int count)
{
    while (count > 0 && !tape->has_failed) {
        const int room = tape->encoder->frame_size - tape->filled;
        const int taken = count < room ? count : room;
        memcpy((float *)tape->frame->data[0] + tape->filled, samples, (size_t)taken * sizeof *samples);
        tape->filled += taken;
        samples += taken;
        count -= taken;
        if (tape->filled == tape->encoder->frame_size && encode(tape) < 0)
            tape->has_failed = 1;
    }
    return !tape->has_failed;
}

int im_tape_show(ImTape *tape, const uint8_t *h264, int size, int whole, int64_t ms)
{
    if (tape->has_failed || tape->file->nb_streams < 2)
        return 0;
    // Two at the same time would not be accepted.
    if (ms <= tape->last_picture_ms)
        ms = tape->last_picture_ms + 1;
    tape->last_picture_ms = ms;
    if (av_new_packet(tape->packet, size) < 0)
        return 0;
    memcpy(tape->packet->data, h264, (size_t)size);
    tape->packet->stream_index = 1;
    tape->packet->pts = tape->packet->dts = ms;
    tape->packet->flags = whole ? AV_PKT_FLAG_KEY : 0;
    av_packet_rescale_ts(tape->packet, (AVRational){1, 1000}, tape->file->streams[1]->time_base);
    tape->has_failed = av_interleaved_write_frame(tape->file, tape->packet) < 0;
    return !tape->has_failed;
}

// Returns whether the file is whole. The tape is gone then.
int im_tape_close(ImTape *tape)
{
    int good = !tape->has_failed && encode(tape) >= 0 && avcodec_send_frame(tape->encoder, NULL) >= 0 && save(tape) >= 0
        && av_write_trailer(tape->file) >= 0;
    avio_flush(tape->way);
    good = good && tape->way->error >= 0;
    forget(tape);
    return good;
}
