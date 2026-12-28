// A file that lies in memory, or comes from somewhere else while it is read, as FFmpeg wants to read it.

#ifndef IM_SOURCE_H
#define IM_SOURCE_H

#include <stddef.h>
#include <stdint.h>

#include <libavformat/avformat.h>

// Writes at most `wanted` bytes from `place` on, which is inside of the file, and returns how many. May wait for them. 0 or
// less if nothing will come.
typedef int (*ImRead)(void *opaque, int64_t place, uint8_t *to, int wanted);

typedef struct {
    ImRead read;
    void *opaque;
    const uint8_t *bytes;
    int64_t size;
    int64_t place;
} Source;

// Opens what is there and finds its streams. `source` and what is behind `opaque` have to outlive the file. Returns NULL if
// FFmpeg does not know it.
AVFormatContext *im_source_open(Source *source, ImRead read, void *opaque, int64_t size);
// The same for a file that is there as a whole. The bytes have to outlive it.
AVFormatContext *im_source_of_bytes(Source *source, const uint8_t *bytes, size_t size);
// NULL is fine.
void im_source_close(AVFormatContext *file);

#endif
