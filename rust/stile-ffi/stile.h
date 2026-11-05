/*
 * Stile FFI — C ABI for the Flutter front-end (dart:ffi).
 *
 * All strings returned by stile_start()/stile_status()/stile_drain_logs() are
 * heap allocated and must be released with stile_free_string(). stile_version()
 * returns a static string that must not be freed.
 *
 * Configuration is passed as UTF-8 JSON (see the Rust `Config` struct).
 */
#ifndef STILE_H
#define STILE_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* VpnService.protect(fd) bridge (Android). Return non-zero on success. */
typedef int32_t (*stile_protect_callback)(int32_t fd);

/* Log sink. level: 1=error 2=warn 3=info 4=debug 5=trace. */
typedef void (*stile_log_callback)(int32_t level, const char *message);

/* Static engine version string; do not free. */
const char *stile_version(void);

/* Install the Android protect bridge. Call before stile_start(). */
void stile_set_protect_callback(stile_protect_callback cb);

/* Install the log sink. Call before stile_start(). */
void stile_set_log_callback(stile_log_callback cb);

/*
 * Start the engine.
 *   config_json : UTF-8 JSON configuration.
 *   tun_fd      : >= 0 to use a host-owned TUN descriptor, -1 to create one.
 * Returns an allocated JSON string: {"ok":true,"tun_name":".."} or
 * {"ok":false,"error":".."}.
 */
char *stile_start(const char *config_json, int32_t tun_fd);

/* Stop the engine and release the TUN device and routes. */
void stile_stop(void);

/* Status as allocated JSON: {"running":bool,"tun_name":..,"stats":{..}}. */
char *stile_status(void);

/* Drain buffered logs as allocated JSON: [{"level":u8,"message":str}]. */
char *stile_drain_logs(void);

/* Release a string returned by the functions above. */
void stile_free_string(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* STILE_H */
