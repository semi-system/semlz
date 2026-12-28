// Takes pictures from a camera, or of a screen, through FFmpeg's devices, and makes them small enough for a call.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libavdevice/avdevice.h>
#include <libavformat/avformat.h>
#include <libavutil/imgutils.h>
#include <libswscale/swscale.h>

#if defined(_WIN32)
static const char SYSTEM[] = "dshow", BEFORE[] = "video=", SCREENS[] = "gdigrab";
#elif defined(__APPLE__)
static const char SYSTEM[] = "avfoundation", BEFORE[] = "", SCREENS[] = "avfoundation";
// It counts screens among the cameras, under this name and a number.
#define SCREEN_NAME "Capture screen "
#else
static const char SYSTEM[] = "v4l2", BEFORE[] = "", SCREENS[] = "x11grab";
#endif

typedef struct ImCamera {
    AVFormatContext *file;
    AVCodecContext *eyes;
    AVPacket *packet;
    AVFrame *frame;
    // One for the other side and one for ourselves.
    AVFrame *sent;
    AVFrame *shown;
    struct SwsContext *for_sent;
    struct SwsContext *for_shown;
    int stream;
    int most_width;
    int most_height;
    int is_screen;
} ImCamera;

typedef struct {
    int32_t width;
    int32_t height;
    // Brightness and then both colours at half the size, without gaps, and the same as RGBA.
    const uint8_t *i420;
    const uint8_t *rgba;
} ImTaken;

// In pixels of the screens themselves, whatever the system enlarges.
typedef struct {
    int32_t index;
    int32_t x;
    int32_t y;
    int32_t width;
    int32_t height;
    int32_t pictures_per_second;
} ImScreen;

static const AVInputFormat *find_format(const char *name)
{
    av_log_set_level(AV_LOG_QUIET);
    avdevice_register_all();
    return av_find_input_format(name);
}

// Tells `found` the id and the name of each camera. The first is the one the system prefers, as far as it says.
void im_camera_list(void (*found)(void *, const char *, const char *), void *with)
{
    const AVInputFormat *format = find_format(SYSTEM);
    AVDeviceInfoList *list = NULL;
    if (!format || avdevice_list_input_sources(format, NULL, NULL, &list) < 0)
        return;
    for (int turn = 0; turn < 2; ++turn) {
        for (int n = 0; n < list->nb_devices; ++n) {
            const AVDeviceInfo *device = list->devices[n];
            int sees = device->nb_media_types == 0;
            for (int type = 0; type < device->nb_media_types; ++type)
                sees |= device->media_types[type] == AVMEDIA_TYPE_VIDEO;
#if defined(SCREEN_NAME)
            const char *name = device->device_description;
            sees &= !name || strncmp(name, SCREEN_NAME, sizeof SCREEN_NAME - 1) != 0;
#endif
            if (sees && device->device_name && (n == list->default_device) == (turn == 0))
                found(with, device->device_name, device->device_description ? device->device_description : "");
        }
    }
    avdevice_free_list_devices(&list);
}

void im_camera_close(ImCamera *camera)
{
    if (!camera)
        return;
    sws_free_context(&camera->for_sent);
    sws_free_context(&camera->for_shown);
    av_frame_free(&camera->sent);
    av_frame_free(&camera->shown);
    av_frame_free(&camera->frame);
    av_packet_free(&camera->packet);
    avcodec_free_context(&camera->eyes);
    avformat_close_input(&camera->file);
    free(camera);
}

static int open_device(ImCamera *camera, const AVInputFormat *format, const char *url)
{
    char size[32];
    snprintf(size, sizeof size, "%dx%d", camera->most_width, camera->most_height);
    // Not every camera can do what would suit us. Whatever it does by itself is better than nothing.
    for (int modest = 0; modest < 3; ++modest) {
        AVDictionary *options = NULL;
        if (modest < 2)
            av_dict_set(&options, "video_size", size, 0);
        if (modest < 1 || strcmp(SYSTEM, "avfoundation") == 0)
            av_dict_set(&options, "framerate", "30", 0);
        camera->file = avformat_alloc_context();
        if (camera->file)
            camera->file->flags |= AVFMT_FLAG_NONBLOCK;
        const int opened = camera->file ? avformat_open_input(&camera->file, url, format, &options) : -1;
        av_dict_free(&options);
        if (opened >= 0)
            return 1;
    }
    return 0;
}

static int open_screen(ImCamera *camera, const AVInputFormat *format, const ImScreen *screen)
{
    char size[32], rate[16], url[256] = "";
    AVDictionary *options = NULL;
    snprintf(rate, sizeof rate, "%d", (int)screen->pictures_per_second);
    av_dict_set(&options, "framerate", rate, 0);
#if defined(__APPLE__)
    (void)size;
    snprintf(url, sizeof url, SCREEN_NAME "%d", (int)screen->index);
    av_dict_set(&options, "capture_cursor", "1", 0);
#else
    snprintf(size, sizeof size, "%dx%d", (int)screen->width, (int)screen->height);
    av_dict_set(&options, "video_size", size, 0);
    av_dict_set(&options, "draw_mouse", "1", 0);
#if defined(_WIN32)
    snprintf(url, sizeof url, "desktop");
    av_dict_set_int(&options, "offset_x", screen->x, 0);
    av_dict_set_int(&options, "offset_y", screen->y, 0);
#else
    const char *display = getenv("DISPLAY");
    snprintf(url, sizeof url, "%s+%d,%d", display ? display : "", (int)screen->x, (int)screen->y);
#endif
#endif
    camera->file = avformat_alloc_context();
    if (camera->file)
        camera->file->flags |= AVFMT_FLAG_NONBLOCK;
    const int opened = camera->file ? avformat_open_input(&camera->file, url, format, &options) : -1;
    av_dict_free(&options);
    return opened >= 0;
}

// Either a camera, by its id, or a screen.
static ImCamera *open_any(const char *id, const ImScreen *screen, int most_width, int most_height)
{
    const AVInputFormat *format = find_format(screen ? SCREENS : SYSTEM);
    ImCamera *camera = format ? calloc(1, sizeof *camera) : NULL;
    const size_t room = (id ? strlen(id) : 0) + sizeof BEFORE;
    char *url = malloc(room);
    if (!camera || !url)
        goto failed;
    snprintf(url, room, "%s%s", BEFORE, id ? id : "");
    camera->is_screen = screen != NULL;
    camera->most_width = most_width;
    camera->most_height = most_height;
    camera->packet = av_packet_alloc();
    camera->frame = av_frame_alloc();
    camera->sent = av_frame_alloc();
    camera->shown = av_frame_alloc();
    camera->for_sent = sws_alloc_context();
    camera->for_shown = sws_alloc_context();
    if (!camera->packet || !camera->frame || !camera->sent || !camera->shown || !camera->for_sent || !camera->for_shown
        || !(screen ? open_screen(camera, format, screen) : open_device(camera, format, url)))
        goto failed;
    camera->for_sent->flags = camera->for_shown->flags = SWS_BILINEAR;
    const AVCodec *codec = NULL;
    camera->stream = av_find_best_stream(camera->file, AVMEDIA_TYPE_VIDEO, -1, -1, &codec, 0);
    camera->eyes = camera->stream >= 0 && codec ? avcodec_alloc_context3(codec) : NULL;
    if (!camera->eyes
        || avcodec_parameters_to_context(camera->eyes, camera->file->streams[camera->stream]->codecpar) < 0)
        goto failed;
    camera->eyes->thread_count = 1;
    if (avcodec_open2(camera->eyes, codec, NULL) < 0)
        goto failed;
    free(url);
    return camera;

failed:
    free(url);
    im_camera_close(camera);
    return NULL;
}

ImCamera *im_camera_open(const char *id, int most_width, int most_height)
{
    return open_any(id, NULL, most_width, most_height);
}

ImCamera *im_screen_open(const ImScreen *screen, int most_width, int most_height)
{
    return open_any(NULL, screen, most_width, most_height);
}

static int prepare(AVFrame *picture, int format, int width, int height)
{
    if (picture->width == width && picture->height == height)
        return av_frame_make_writable(picture) >= 0;
    av_frame_unref(picture);
    picture->format = format;
    picture->width = width;
    picture->height = height;
    picture->color_range = format == AV_PIX_FMT_RGBA ? AVCOL_RANGE_JPEG : AVCOL_RANGE_MPEG;
    // Everything lies in one piece without gaps.
    const int size = av_image_get_buffer_size(format, width, height, 1);
    picture->buf[0] = size > 0 ? av_buffer_alloc((size_t)size) : NULL;
    return picture->buf[0]
        && av_image_fill_arrays(picture->data, picture->linesize, picture->buf[0]->data, format, width, height, 1) >= 0;
}

static int paint(ImCamera *camera)
{
    const AVFrame *frame = camera->frame;
    if (frame->width <= 0 || frame->height <= 0)
        return 0;
    double part = 1;
    if ((double)camera->most_width / frame->width < part)
        part = (double)camera->most_width / frame->width;
    if ((double)camera->most_height / frame->height < part)
        part = (double)camera->most_height / frame->height;
    const int width = (int)(frame->width * part) & ~1, height = (int)(frame->height * part) & ~1;
    return width >= 16 && height >= 16 && prepare(camera->sent, AV_PIX_FMT_YUV420P, width, height)
        && prepare(camera->shown, AV_PIX_FMT_RGBA, width, height)
        && sws_scale_frame(camera->for_sent, camera->sent, frame) >= 0
        && sws_scale_frame(camera->for_shown, camera->shown, camera->sent) >= 0;
}

// Returns 1 with the latest picture, which stays until the next call, 0 if there is no new one, and -1 if the camera
// is gone. Never waits for a camera, and for a screen at most until its next picture.
int im_camera_take(ImCamera *camera, ImTaken *taken)
{
    int fresh = 0;
    // What has piled up is passed over.
    for (int most = 0; most < 30 && !(fresh && camera->is_screen); ++most) {
        const int read = av_read_frame(camera->file, camera->packet);
        if (read == AVERROR(EAGAIN))
            break;
        if (read < 0)
            return -1;
        if (camera->packet->stream_index == camera->stream
            && avcodec_send_packet(camera->eyes, camera->packet) >= 0) {
            while (avcodec_receive_frame(camera->eyes, camera->frame) >= 0) {
                fresh = paint(camera);
                av_frame_unref(camera->frame);
            }
        }
        av_packet_unref(camera->packet);
    }
    if (fresh) {
        taken->width = camera->sent->width;
        taken->height = camera->sent->height;
        taken->i420 = camera->sent->data[0];
        taken->rgba = camera->shown->data[0];
    }
    return fresh;
}
