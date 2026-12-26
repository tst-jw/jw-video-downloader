#ifndef JWVD_CORE_H
#define JWVD_CORE_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* JW Video Downloader — original routines, native bridge DEV.
 * Input max 64 MiB; NULL only when len == 0. Caller owns valid buffer memory.
 * Return: required output byte length (no terminating NUL). If out == NULL
 * or cap is smaller, no bytes are written. Negative: -1 invalid argument,
 * -2 invalid UTF-8, -3 internal error. No allocation to free across the ABI.
 * MD5 is for comparison with catalogue checksums, not a security guarantee.
 */
intptr_t jwvd_vtt_to_srt(const uint8_t *input, size_t len, uint8_t *out, size_t cap);
intptr_t jwvd_md5_bytes(const uint8_t *input, size_t len, uint8_t *out, size_t cap);
#ifdef __cplusplus
}
#endif
#endif
