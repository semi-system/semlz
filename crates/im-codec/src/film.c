// Reads films that lie in memory as a whole: pictures as RGBA, sound as pairs of floats. The bytes
// come from strangers: everything about them is checked by FFmpeg, and sizes are limited here.

#include "source.h"

#include <stdlib.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libavutil/channel_layout.h>
#include <libavutil/display.h>
#include <libavutil/imgutils.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>

enum { MOST_PIXELS = 4096 * 2304, THREADS = 4 };

typedef struct {
    int32_t width;
    int32_t height;
    // Clockwise, in quarters.
    int32_t turns;
    int32_t has_sound;
    int64_t duration_ms;
} ImFilmInfo;

// What was read. `data` and `samples` stay until the next call.
typedef struct {
    int64_t ms;
    const uint8_t *data;
    const float *samples;
    // Pairs of samples.
    int32_t count;
} ImPiece;

enum { IM_END = 0, IM_PICTURE = 1, IM_SOUND = 2 };

typedef struct ImFilm {
    Source source;
    AVFormatContext *file;
    AVCodecContext *eyes;
    AVCodecContext *ears;
    int picture_stream;
    int sound_stream;
    AVPacket *packet;
    AVFrame *frame;
    AVFrame *painted;
    struct SwsContext *painter;
    SwrContext *mixer;
    // What the mixer was made for. It would read past the end of a frame with fewer channels.
    AVChannelLayout layout;
    int format;
    int sound_rate;
    int rate;
    float *samples;
    int room;
    int ending;
    // Whatever ends before is passed over.
    int64_t from_ms;
} ImFilm;

static AVCodecContext *open_decoder(AVFormatContext *file, int stream, const AVCodec *codec)
{
    if (stream < 0 || !codec)
        return NULL;
    AVCodecContext *decoder = avcodec_alloc_context3(codec);
    if (!decoder)
        return NULL;
    decoder->max_pixels = MOST_PIXELS;
    decoder->thread_count = THREADS;
    if (avcodec_parameters_to_context(decoder, file->streams[stream]->codecpar) < 0
        || avcodec_open2(decoder, codec, NULL) < 0)
        avcodec_free_context(&decoder);
    return decoder;
}

static int quarter_turns(const AVCodecParameters *about)
{
    const AVPacketSideData *matrix =
        av_packet_side_data_get(about->coded_side_data, about->nb_coded_side_data, AV_PKT_DATA_DISPLAYMATRIX);
    if (!matrix || matrix->size < 9 * sizeof(int32_t))
        return 0;
    const double degrees = av_display_rotation_get((const int32_t *)matrix->data);
    if (!(degrees >= -360 && degrees <= 360))
        return 0; // Not a number.
    return ((int)(-degrees / 90 + (degrees > 0 ? -0.5 : 0.5)) % 4 + 4) % 4;
}

void im_film_close(ImFilm *film)
{
    if (!film)
        return;
    sws_freeContext(film->painter);
    swr_free(&film->mixer);
    av_channel_layout_uninit(&film->layout);
    av_frame_free(&film->painted);
    av_frame_free(&film->frame);
    av_packet_free(&film->packet);
    avcodec_free_context(&film->eyes);
    avcodec_free_context(&film->ears);
    im_source_close(film->file);
    free(film->samples);
    free(film);
}

// Pictures are made at most `most_side` wide and high; sound comes at `rate`. The bytes have to stay.
// Returns NULL if there is nothing to see.
ImFilm *im_film_open(const uint8_t *bytes, size_t size, int most_side, int rate, ImFilmInfo *info)
{
    ImFilm *film = calloc(1, sizeof *film);
    if (!film || most_side < 16 || rate < 1000 || rate > 768000)
        goto failed;
    film->rate = rate;
    film->file = im_source_open(&film->source, bytes, size);
    film->packet = av_packet_alloc();
    film->frame = av_frame_alloc();
    film->painted = av_frame_alloc();
    if (!film->file || !film->packet || !film->frame || !film->painted)
        goto failed;
    const AVCodec *codec = NULL;
    film->picture_stream = av_find_best_stream(film->file, AVMEDIA_TYPE_VIDEO, -1, -1, &codec, 0);
    film->eyes = open_decoder(film->file, film->picture_stream, codec);
    if (!film->eyes)
        goto failed;
    codec = NULL;
    film->sound_stream = av_find_best_stream(film->file, AVMEDIA_TYPE_AUDIO, -1, film->picture_stream, &codec, 0);
    film->ears = open_decoder(film->file, film->sound_stream, codec);

    const AVStream *stream = film->file->streams[film->picture_stream];
    int64_t width = film->eyes->width, height = film->eyes->height;
    if (width <= 0 || height <= 0 || width * height > MOST_PIXELS)
        goto failed;
    const AVRational shape = av_guess_sample_aspect_ratio(film->file, (AVStream *)stream, NULL);
    if (shape.num > 0 && shape.den > 0 && shape.num < 100 * (int64_t)shape.den && shape.den < 100 * (int64_t)shape.num)
        width = FFMAX(1, width * shape.num / shape.den);
    const int64_t side = FFMAX(width, height);
    if (side > most_side) {
        width = FFMAX(1, width * most_side / side);
        height = FFMAX(1, height * most_side / side);
    }
    film->painted->format = AV_PIX_FMT_RGBA;
    film->painted->width = (int)width;
    film->painted->height = (int)height;
    // One row after the other, without gaps.
    if (av_frame_get_buffer(film->painted, 1) < 0 || film->painted->linesize[0] != width * 4)
        goto failed;
    film->painter = sws_alloc_context();
    if (!film->painter)
        goto failed;
    film->painter->flags = SWS_BILINEAR;
    *info = (ImFilmInfo){
        .width = (int32_t)width,
        .height = (int32_t)height,
        .turns = quarter_turns(stream->codecpar),
        .has_sound = film->ears != NULL,
        .duration_ms = film->file->duration > 0 ? film->file->duration / (AV_TIME_BASE / 1000) : 0,
    };
    return film;

failed:
    im_film_close(film);
    return NULL;
}

static int64_t time_of(const ImFilm *film, int stream)
{
    const int64_t time = film->frame->best_effort_timestamp;
    const int64_t start = film->file->start_time == AV_NOPTS_VALUE ? 0 : film->file->start_time;
    if (time == AV_NOPTS_VALUE)
        return -1;
    const int64_t ms = av_rescale_q(time, film->file->streams[stream]->time_base, (AVRational){1, 1000});
    return ms - start / (AV_TIME_BASE / 1000);
}

static int paint(ImFilm *film, ImPiece *piece)
{
    AVFrame *frame = film->frame;
    piece->ms = time_of(film, film->picture_stream);
    const int64_t shown = av_rescale_q(frame->duration, film->file->streams[film->picture_stream]->time_base,
                                       (AVRational){1, 1000});
    const int early = piece->ms >= 0 && piece->ms + shown < film->from_ms;
    int good = 0;
    if (!early && (int64_t)frame->width * frame->height <= MOST_PIXELS) {
        frame->sample_aspect_ratio = film->painted->sample_aspect_ratio;
        good = av_frame_make_writable(film->painted) >= 0 && sws_scale_frame(film->painter, film->painted, frame) >= 0;
    }
    av_frame_unref(frame);
    piece->data = film->painted->data[0];
    return good;
}

static int mix(ImFilm *film, ImPiece *piece)
{
    AVFrame *frame = film->frame;
    int count = 0;
    piece->ms = time_of(film, film->sound_stream);
    if (piece->ms >= 0 && piece->ms < film->from_ms)
        goto end;
    if (!film->mixer) {
        const AVChannelLayout pair = AV_CHANNEL_LAYOUT_STEREO;
        if (frame->sample_rate <= 0
            || swr_alloc_set_opts2(&film->mixer, &pair, AV_SAMPLE_FMT_FLT, film->rate, &frame->ch_layout, frame->format,
                                   frame->sample_rate, 0, NULL) < 0
            || swr_init(film->mixer) < 0 || av_channel_layout_copy(&film->layout, &frame->ch_layout) < 0) {
            swr_free(&film->mixer);
            goto end;
        }
        film->format = frame->format;
        film->sound_rate = frame->sample_rate;
    }
    if (frame->sample_rate != film->sound_rate || frame->format != film->format
        || av_channel_layout_compare(&frame->ch_layout, &film->layout) != 0)
        goto end;
    const int expected = swr_get_out_samples(film->mixer, frame->nb_samples);
    if (expected <= 0 || expected > 1 << 22)
        goto end;
    if (expected > film->room) {
        float *larger = realloc(film->samples, (size_t)expected * 2 * sizeof *larger);
        if (!larger)
            goto end;
        film->samples = larger;
        film->room = expected;
    }
    uint8_t *out = (uint8_t *)film->samples;
    count = swr_convert(film->mixer, &out, film->room, (const uint8_t **)frame->extended_data, frame->nb_samples);
end:
    av_frame_unref(frame);
    piece->samples = film->samples;
    piece->count = count;
    return count > 0;
}

// Returns what `piece` holds then, one of the three.
int im_film_read(ImFilm *film, ImPiece *piece)
{
    *piece = (ImPiece){0};
    for (;;) {
        const int seen = avcodec_receive_frame(film->eyes, film->frame);
        if (seen >= 0) {
            if (paint(film, piece))
                return IM_PICTURE;
            continue;
        }
        const int heard = film->ears ? avcodec_receive_frame(film->ears, film->frame) : AVERROR_EOF;
        if (heard >= 0) {
            if (mix(film, piece))
                return IM_SOUND;
            continue;
        }
        if (film->ending)
            return IM_END;
        if (av_read_frame(film->file, film->packet) < 0) {
            film->ending = 1;
            avcodec_send_packet(film->eyes, NULL);
            if (film->ears)
                avcodec_send_packet(film->ears, NULL);
            continue;
        }
        // What cannot be decoded is left out.
        if (film->packet->stream_index == film->picture_stream)
            avcodec_send_packet(film->eyes, film->packet);
        else if (film->ears && film->packet->stream_index == film->sound_stream)
            avcodec_send_packet(film->ears, film->packet);
        av_packet_unref(film->packet);
    }
}

void im_film_seek(ImFilm *film, int64_t ms)
{
    const int64_t start = film->file->start_time == AV_NOPTS_VALUE ? 0 : film->file->start_time;
    // To the last picture before it that stands by itself.
    av_seek_frame(film->file, -1, ms * (AV_TIME_BASE / 1000) + start, AVSEEK_FLAG_BACKWARD);
    avcodec_flush_buffers(film->eyes);
    if (film->ears)
        avcodec_flush_buffers(film->ears);
    swr_free(&film->mixer);
    av_channel_layout_uninit(&film->layout);
    film->from_ms = ms;
    film->ending = 0;
}
