/* Takes the echo of the loudspeaker, noise and rumble out of what a microphone hears, and evens out how loud
   somebody speaks: the audio processing of WebRTC behind a plain interface. The library needs nothing but the
   operating system.

   Sound is one channel at 16 kHz, as numbers from -1 to 1. A cleaner may move between threads, but only one of
   them may use it at a time. */
#ifndef WEBRTC_H
#define WEBRTC_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The number that webrtc_interface() returns. It changes whenever something here does. */
#define WEBRTC_INTERFACE 1

typedef struct webrtc_cleaner webrtc_cleaner;

int webrtc_interface(void);

/* NULL if that fails. */
webrtc_cleaner *webrtc_cleaner_new(void);

/* Both are of the same moment: what the loudspeaker plays, and what the microphone hears, which is replaced by
   the voice alone. `samples` has to be a multiple of 160, which is 10 ms. Returns 0 if it was done; otherwise
   what the microphone heard is as it was. */
int webrtc_cleaner_clean(webrtc_cleaner *cleaner, const float *played, float *heard, size_t samples);

/* NULL is fine. */
void webrtc_cleaner_free(webrtc_cleaner *cleaner);

#ifdef __cplusplus
}
#endif
#endif
