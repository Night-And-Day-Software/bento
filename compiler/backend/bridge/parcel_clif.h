#ifndef PARCEL_CLIF_H
#define PARCEL_CLIF_H
#include <stdint.h>
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Handles belong to the calling thread. Negative results indicate failure.
   Pass UTF-8 C strings. All inputs are borrowed for the duration of the call. */
int64_t kc_cache_start(const char *output, int32_t optimize, int32_t verbose);
int64_t kc_cache_input(const uint8_t *data, size_t len);
int64_t kc_cache_watch(const char *key, const uint8_t *data, size_t len);
int64_t kc_cache_fresh(void);
int64_t kc_cache_save(const char *binary);
int64_t kc_new(int32_t optimize);
int64_t kc_declare(int64_t handle, const char *name, const char *signature, int32_t imported);
int64_t kc_debug_file(int64_t handle, const char *path, const char *source);
int64_t kc_debug_function(int64_t handle, const char *path, const char *name);
int64_t kc_debug_local(int64_t handle, const char *name, const char *ty, int64_t offset);
int64_t kc_debug_block(int64_t handle, int64_t block, int64_t start);
/* Generated bodies omit imports and use module IDs for fnN and gvN. */
int64_t kc_define_native(int64_t handle, int64_t function, const char *clif);
int64_t kc_inspect(int64_t handle, int64_t function, const char *clif);
int64_t kc_define(int64_t handle, int64_t function, const char *clif);
int64_t kc_float_bits(const char *input, int32_t single);
int64_t kc_data(int64_t handle, const char *name, const uint8_t *bytes, size_t size);
/* Both operations consume the handle, including on output errors. */
int64_t kc_emit(int64_t handle, const char *path);
int64_t kc_free(int64_t handle);
/* Borrowed until the next failed operation or thread exit. */
const char *kc_error(void);
#ifdef __cplusplus
}
#endif
#endif
