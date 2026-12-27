// Turns the pictures of a call into RGBA, each as soon as it is there. They come from strangers: FFmpeg
// checks everything about them, and sizes are limited here.

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libswscale/swscale.h>

enum { MOST_PIXELS = 1920 * 1088, MOST_BYTES = 4 << 20 };

typedef struct {
    int32_t width;
    int32_t height;
    // One row after the other, until the next call.
    const uint8_t *data;
} ImSeen;

typedef struct ImSight {
    AVCodecContext *eyes;
    AVPacket *packet;
    AVFrame *frame;
    AVFrame *painted;
    struct SwsContext *painter;
} ImSight;

void im_sight_close(ImSight *sight)
{
    if (!sight)
        return;
    sws_free_context(&sight->painter);
    av_frame_free(&sight->painted);
    av_frame_free(&sight->frame);
    av_packet_free(&sight->packet);
    avcodec_free_context(&sight->eyes);
    free(sight);
}

ImSight *im_sight_open(void)
{
    // Whatever is wrong with them is told to the caller.
    av_log_set_level(AV_LOG_QUIET);
    ImSight *sight = calloc(1, sizeof *sight);
    if (!sight)
        return NULL;
    const AVCodec *codec = avcodec_find_decoder(AV_CODEC_ID_H264);
    sight->eyes = codec ? avcodec_alloc_context3(codec) : NULL;
    sight->packet = av_packet_alloc();
    sight->frame = av_frame_alloc();
    sight->painted = av_frame_alloc();
    sight->painter = sws_alloc_context();
    if (!sight->eyes || !sight->packet || !sight->frame || !sight->painted || !sight->painter)
        goto failed;
    sight->painter->flags = SWS_BILINEAR;
    sight->eyes->max_pixels = MOST_PIXELS;
    // More threads would each hold a picture back.
    sight->eyes->thread_count = 1;
    sight->eyes->flags |= AV_CODEC_FLAG_LOW_DELAY;
    if (avcodec_open2(sight->eyes, codec, NULL) < 0)
        goto failed;
    return sight;

failed:
    im_sight_close(sight);
    return NULL;
}

static int paint(ImSight *sight)
{
    const AVFrame *frame = sight->frame;
    AVFrame *painted = sight->painted;
    if (frame->width <= 0 || frame->height <= 0 || (int64_t)frame->width * frame->height > MOST_PIXELS)
        return 0;
    if (painted->width != frame->width || painted->height != frame->height) {
        av_frame_unref(painted);
        painted->format = AV_PIX_FMT_RGBA;
        painted->width = frame->width;
        painted->height = frame->height;
        if (av_frame_get_buffer(painted, 1) < 0 || painted->linesize[0] != frame->width * 4) {
            av_frame_unref(painted);
            return 0;
        }
    }
    return sws_scale_frame(sight->painter, painted, frame) >= 0;
}

// Returns 1 with a picture, 0 if there is none yet, and -1 if these bytes cannot be read, so that
// nothing that builds upon them can be either.
int im_sight_look(ImSight *sight, const uint8_t *bytes, size_t size, ImSeen *seen)
{
    if (size == 0 || size > MOST_BYTES || av_new_packet(sight->packet, (int)size) < 0)
        return -1;
    memcpy(sight->packet->data, bytes, size);
    const int sent = avcodec_send_packet(sight->eyes, sight->packet);
    av_packet_unref(sight->packet);
    if (sent < 0)
        return -1;
    int result = 0;
    int answer;
    while ((answer = avcodec_receive_frame(sight->eyes, sight->frame)) >= 0) {
        if (sight->frame->flags & AV_FRAME_FLAG_CORRUPT || sight->frame->decode_error_flags)
            result = -1;
        else if (result >= 0 && paint(sight))
            result = 1;
        av_frame_unref(sight->frame);
    }
    if (answer != AVERROR(EAGAIN))
        return -1;
    if (result == 1) {
        seen->width = sight->painted->width;
        seen->height = sight->painted->height;
        seen->data = sight->painted->data[0];
    }
    return result;
}
