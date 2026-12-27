/* Reads the text in a picture. A dynamic library of its own with nothing but the system beneath it, which any
 * language can use. `tools/build_ocr.sh` makes it from Tesseract and Leptonica.
 *
 * A reader belongs to one thread at a time. Nothing here ever throws. */
#ifndef SEMLZ_OCR_H
#define SEMLZ_OCR_H

#include <stddef.h>
#include <stdint.h>

#ifdef _WIN32
#define OCR_API __declspec(dllexport)
#else
#define OCR_API __attribute__((visibility("default")))
#endif

#ifdef __cplusplus
extern "C" {
#endif

/* The number that ocr_interface() returns. It changes whenever something here does. */
#define OCR_INTERFACE 2

typedef struct ocr_reader ocr_reader;

typedef struct ocr_word {
  const char *text; /* in UTF-8 */
  int32_t x, y, width, height;
  int32_t line;       /* counted from 0, in the order in which one reads */
  int32_t confidence; /* from 0 to 100 */
} ocr_word;

/* Is given `context` now and then, from the same thread. Anything but 0 ends the reading. */
typedef int (*ocr_stop)(void *context);

OCR_API int ocr_interface(void);

/* From now on the thread that calls this lets all others go first. There is no way back on every system, so it should
 * be a thread that does nothing else. */
OCR_API void ocr_give_way(void);

/* `data` is a file `.traineddata` with the name `language`. It is copied. NULL if it cannot be used. */
OCR_API ocr_reader *ocr_new(const uint8_t *data, size_t size, const char *language);

/* `grey` are rows of one byte for each point, 255 being white. Returns 0 if it worked, 1 if it was stopped and 2 if
 * it failed. The words belong to the reader, and are good until it reads again or is freed. */
OCR_API int ocr_read(ocr_reader *reader, const uint8_t *grey, int32_t width, int32_t height, ocr_stop stop,
                     void *context, const ocr_word **words, size_t *count);

OCR_API void ocr_free(ocr_reader *reader);

#ifdef __cplusplus
}
#endif

#endif
