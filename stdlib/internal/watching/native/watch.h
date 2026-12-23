// The native FSEvents watcher that `File_Watcher` calls on macOS (watch.c).
#ifndef PORTABLE_WATCH_H
#define PORTABLE_WATCH_H
#include <stdint.h>

// Seconds on the monotonic clock, or a negative number when it cannot be read.
double portable_watch_time(void);
// Starts watching `path`; `latency` is the coalescing delay in seconds and `limit` the bytes of events it may queue.
void *portable_watch_create(const char *path, double latency, uint64_t limit);
// The FSEvents stream of a watch.
void *portable_watch_stream(void *handle);
// The path the watch was started on, and its length in `bytes`.
const char *portable_watch_root(void *handle, uint64_t *bytes);
// Takes the next queued event: its path (to give back with `portable_watch_free`), length, FSEvents flags and time.
int portable_watch_pop(void *handle, char **path, uint64_t *bytes, uint32_t *flags, double *time);
// Gives back a path that `portable_watch_pop` returned.
void portable_watch_free(void *pointer);
// The `errno` value the watch failed with, or zero.
int portable_watch_error(void *handle);
// The `File_Change_Event` bits of FSEvents flags.
uint32_t portable_watch_classify(uint32_t flags);
// Stops and frees the watch; `released` tells whether the stream was released.
int portable_watch_close_v2(void *handle, int *released);

#endif
