// What the standard library calls in the host of a WebAssembly program: the page's JavaScript
// (crates/jai-wasm/js), or the sandbox that answers by name. No library is named: each is an import.
#include <stdint.h>

// Whether the page provides the host procedure `name` (0 when it has no host at all).
uint32_t jai_host_provides(const uint8_t *name, uint64_t count);

// Fetches `path` relative to the page's asset base. A positive handle on success; 0 or less when it
// is refused, missing or too large. Suspends the program while the page waits.
int64_t jai_asset_fetch(const uint8_t *path, uint64_t count);
// The byte count of a fetched asset.
int64_t jai_asset_size(int64_t handle);
// Copies a fetched asset into `buffer` (exactly its size) and forgets it. 1 on success.
uint32_t jai_asset_take(int64_t handle, uint8_t *buffer, uint64_t count);

// Extensions/Storage in a page. `program` names whose saves and `name` which one; both are UTF-8.
// The status is the value of `Storage_Error`, 0 for success. Each of save, load, delete and list
// suspends the program while the page waits.
int32_t jai_storage_save(const uint8_t *program, uint64_t program_count, const uint8_t *name, uint64_t name_count, const uint8_t *data, uint64_t count);
// A positive handle on the saved bytes, or minus the error.
int64_t jai_storage_load(const uint8_t *program, uint64_t program_count, const uint8_t *name, uint64_t name_count);
int32_t jai_storage_delete(const uint8_t *program, uint64_t program_count, const uint8_t *name, uint64_t name_count);
// A positive handle on every saved name, each ending in a NUL, or minus the error.
int64_t jai_storage_list(const uint8_t *program, uint64_t program_count);
// The byte count behind a handle of load or list.
int64_t jai_storage_size(int64_t handle);
// Copies the bytes behind a handle into `buffer` (exactly their count) and forgets them. 1 on success.
uint32_t jai_storage_take(int64_t handle, uint8_t *buffer, uint64_t count);

// Extensions/Http in a page. A negative result is minus a `Client_Error_Kind`, and
// `jai_http_error` then says why. `headers` is each name and value followed by a NUL. `follow` 0
// refuses redirects. `timeout_ms` covers the whole request, 0 for none. Returns a positive handle
// once the response head has arrived; open and read suspend the program while the page waits.
int64_t jai_http_open(const uint8_t *method, uint64_t method_count, const uint8_t *url, uint64_t url_count, const uint8_t *headers, uint64_t headers_count, const uint8_t *body, uint64_t body_count, int64_t timeout_ms, uint32_t follow);
int32_t jai_http_status(int64_t handle);
// The byte count of the reason phrase and headers of a response, and a copy of them into `buffer`:
// the reason, then each name and value, each followed by a NUL.
int64_t jai_http_head_size(int64_t handle);
void jai_http_head(int64_t handle, uint8_t *buffer, uint64_t count);
// The next bytes of the body, at most `capacity`: their count, 0 at the end.
int64_t jai_http_read(int64_t handle, uint8_t *buffer, uint64_t capacity);
// The text of the last failure, at most `capacity` bytes; returns their count.
uint64_t jai_http_error(uint8_t *buffer, uint64_t capacity);
// Cancels what is left of the request and forgets the handle.
void jai_http_close(int64_t handle);

// A stream of interleaved s16 frames; 0 when the page cannot play.
uint32_t jai_audio_open(uint32_t rate, uint32_t channels);
// Queues `frames` whole frames at `data`; 0 when the stream is gone.
uint32_t jai_audio_put(uint32_t handle, const int16_t *data, uint64_t frames);
// Frames queued and not yet played.
uint64_t jai_audio_queued(uint32_t handle);
// Drops every queued frame.
void jai_audio_clear(uint32_t handle);
// Stops (1) or restarts (0) playing; queued frames stay.
void jai_audio_pause(uint32_t handle, uint32_t paused);
// Stops the stream and frees it.
void jai_audio_close(uint32_t handle);

// Tells the runtime of a program built with `-coverage` where a test starts.
void jaic_coverage_mark(const uint8_t *name, int64_t count);

// Whether the page has WebGPU.
uint32_t jai_webgpu_available(void);
// Writes the next finished callback that `how` allows into `record`; 0 when none is ready. Also
// marks which of `futures` completed.
uint32_t jai_webgpu_poll(void *record, void *futures, uint64_t count, uint32_t how);
// Suspends until one of `futures` completed or `timeout_ns` passed (count 0: one turn of the page).
uint32_t jai_webgpu_wait(void *futures, uint64_t count, uint64_t timeout_ns);
// A future that completes at the page's next animation frame.
uint64_t jai_webgpu_request_frame(void);
// The canvas size in pixels.
void jai_canvas_size(uint32_t *width, uint32_t *height);
// The interpreter's thread scheduler (not the page): lets the other threads that can run now run
// first; returns whether any other thread may still run, so the caller should wait in slices.
uint32_t jai_sched_yield_for_wait(void);

// Writes the next canvas event into `event`, a `Canvas_Event` of `Input`; 0 when there is none.
uint32_t jai_canvas_poll_event(void *event);
// Where the pointer is over the canvas; 0 when it is not.
uint32_t jai_canvas_pointer(int32_t *x, int32_t *y);

int32_t jai_websocket_open(const uint8_t *url, int32_t length);
int32_t jai_websocket_state(int32_t handle);
int32_t jai_websocket_send(int32_t handle, const uint8_t *data, int32_t length);
uint32_t jai_websocket_peek(int32_t handle, int64_t *size, uint32_t *text);
int64_t jai_websocket_take(int32_t handle, uint8_t *buffer, int64_t capacity);
int32_t jai_websocket_close_code(int32_t handle);
void jai_websocket_close(int32_t handle);
void jai_websocket_free(int32_t handle);
