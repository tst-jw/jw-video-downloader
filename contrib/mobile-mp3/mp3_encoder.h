#ifndef JWVD_MP3_ENCODER_H
#define JWVD_MP3_ENCODER_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* PCM16, interleaved, one or two channels. Sink returns zero on success.
 * Caller owns the source and temporary output; publish only after finish succeeds.
 * No global state. Process at most 4096 frames per call. */
typedef struct jwvd_mp3 jwvd_mp3;
typedef int (*jwvd_mp3_sink)(const uint8_t *, size_t, void *);
jwvd_mp3 *jwvd_mp3_create(int input_hz, int channels, int bitrate_kbps,
                          jwvd_mp3_sink sink, void *context);
int jwvd_mp3_write(jwvd_mp3 *, const int16_t *, size_t frames);
int jwvd_mp3_finish(jwvd_mp3 *);
void jwvd_mp3_destroy(jwvd_mp3 *);
#ifdef __cplusplus
}
#endif
#endif
