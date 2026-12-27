#include "source.h"

#include <string.h>

enum { BUFFER = 16 * 1024 };

static int read_bytes(void *opaque, uint8_t *to, int wanted)
{
    Source *source = opaque;
    const int64_t left = source->size - source->place;
    if (left <= 0)
        return AVERROR_EOF;
    const int count = left < wanted ? (int)left : wanted;
    memcpy(to, source->bytes + source->place, (size_t)count);
    source->place += count;
    return count;
}

static int64_t seek_bytes(void *opaque, int64_t offset, int whence)
{
    Source *source = opaque;
    switch (whence & ~AVSEEK_FORCE) {
    case AVSEEK_SIZE:
        return source->size;
    case SEEK_SET:
        break;
    case SEEK_CUR:
        offset += source->place;
        break;
    case SEEK_END:
        offset += source->size;
        break;
    default:
        return AVERROR(EINVAL);
    }
    if (offset < 0 || offset > source->size)
        return AVERROR(EINVAL);
    source->place = offset;
    return offset;
}

static void free_reader(AVIOContext *io)
{
    if (io) {
        av_freep(&io->buffer);
        avio_context_free(&io);
    }
}

AVFormatContext *im_source_open(Source *source, const uint8_t *bytes, size_t size)
{
    if (!bytes || size == 0 || size > INT32_MAX)
        return NULL;
    av_log_set_level(AV_LOG_QUIET);
    *source = (Source){bytes, (int64_t)size, 0};
    AVFormatContext *file = avformat_alloc_context();
    uint8_t *buffer = av_malloc(BUFFER);
    AVIOContext *io = buffer ? avio_alloc_context(buffer, BUFFER, 0, source, read_bytes, NULL, seek_bytes) : NULL;
    if (!io)
        av_free(buffer);
    if (!file || !io) {
        avformat_free_context(file);
        free_reader(io);
        return NULL;
    }
    file->pb = io;
    // Frees `file` if it fails, but never the reader.
    if (avformat_open_input(&file, NULL, NULL, NULL) < 0) {
        free_reader(io);
        return NULL;
    }
    if (avformat_find_stream_info(file, NULL) < 0) {
        im_source_close(file);
        return NULL;
    }
    return file;
}

void im_source_close(AVFormatContext *file)
{
    if (!file)
        return;
    AVIOContext *io = file->pb;
    avformat_close_input(&file);
    free_reader(io);
}
