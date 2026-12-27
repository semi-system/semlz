// A file that lies in memory as a whole, as FFmpeg wants to read it.

#ifndef IM_SOURCE_H
#define IM_SOURCE_H

#include <stddef.h>
#include <stdint.h>

#include <libavformat/avformat.h>

typedef struct {
    const uint8_t *bytes;
    int64_t size;
    int64_t place;
} Source;

// Opens what is there and finds its streams. `source` and the bytes have to outlive the file. Returns
// NULL if FFmpeg does not know it.
AVFormatContext *im_source_open(Source *source, const uint8_t *bytes, size_t size);
// NULL is fine.
void im_source_close(AVFormatContext *file);

#endif
