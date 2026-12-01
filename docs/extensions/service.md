# Compile-time services

A service is a long-lived Jai program that compile-time code can query. It keeps state that is too slow to rebuild on every `#run`, such as a database connection used to learn a query's column types. The compiler starts it on the first call and keeps it running. In the editor, a slow answer never blocks a keystroke.

```jai
// service.jai: the service side
Service :: #import "Extensions/Service";
main :: () {
    Service.serve((request: string) -> (Service.Status, string) {
        return .OK, to_upper_copy(request);
    });
}
```

```jai
// any file: the compile-time side
Service :: #import "Extensions/Service";
SERVICE :: #run tprint("%service.jai", #filepath);

ANSWER :: #run -> string {
    status, reply := Service.call(SERVICE, "hello");
    if status != .OK  Service.unknown(reply);   // pending, unavailable or failed
    return reply;
};
```

Pass an absolute service path built from `#filepath`.

## Handling the answer

| `Status` | Meaning |
| --- | --- |
| `.OK` | `reply` is the answer: use it |
| `.PENDING` | editor only, answer not in yet: `Service.unknown(...)` |
| `.UNAVAILABLE` | no service here (no `jaic`, a sandbox, or the service said so): `Service.unknown(reply)` |
| `.FAILED` | crashed, timed out, out of memory or errored: report `reply` as an error |

`Service.unknown(message)` ends the compile-time call. In a build it is an error carrying `message`. In the editor it reports nothing and checking continues.

Outside compile-time execution, in the playground and in untrusted workspaces, `Service.call` answers `.UNAVAILABLE`.

## Limits and restarts

- Each request has 30 seconds. Each worker gets `JAIC_MEMORY_LIMIT=1G`, and exit code 120 reports as "used more than 1024 MiB".
- Idle workers stop after 10 minutes.
- After a crash or timeout the service is not restarted for 1 second; the wait doubles up to 60 seconds, and a good answer resets it.
- Failure messages include the last 4 KiB of the service's stderr.
- A fingerprint of the `.jai` files up to two folders below the service, plus `jaic`, is checked at most once a second. A change restarts the worker.
- The service runs `jaic <file> -interp` in the file's folder. `jaic` is the one next to the executable (through symlinks), else the first on `PATH`. With neither, the call answers that no `jaic` was found.
- Services are not available on wasm32, which has no processes.

## In the editor

The editor answers only for trusted compiles. Answers are cached by service and request text. A new request waits 50 ms, then answers `.PENDING`. Failed and unavailable answers are asked again after 10 seconds.

While any request is pending, the message loop polls every 25 ms. When an answer arrives, all cached compiles are dropped and open files are re-published.

`unknown` becomes the `unknown-result` diagnostic at the `#run`. Like `Untrusted`, it drops the error and the rest of the file is still checked.

## How service calls are routed

`Service.call` runs the `#compiler` hook `compile_time_service` (`interp/calls.rs`), which passes the request to `Host::service` and copies the reply into interpreter memory. Native builds use the process-wide `Services::global()` (`crates/jaic/src/service.rs`), which runs one manager thread per service file and starts the worker on its first job. The language server's sandbox host answers through an optional `ServiceProvider`; `EditorServices` (`crates/jai-language-server/src/services.rs`) is that provider.

The wire format is frames of an 8-byte little-endian length plus bytes. An answer starts with a status byte. `Service.serve` moves answers to a copy of stdout and points stdout at stderr, so handler output cannot corrupt a frame and lands in the stderr tail kept for crash messages.

`unknown` traps with `TrapKind::Unknown`.

## Changing it

- New status: add it to `ServiceStatus` (`service.rs`), `Status` (`module.jai`) and the table above. `read_answer` rejects unknown statuses, and a service may never send `PENDING`.
- Limits live in `ServiceConfig`. Native builds use the default and jailsp builds its own in `native_environment`. Neither reads `jacket.toml`.
- Editor timings: constants at the top of `services.rs` and `SERVICE_POLL` in `main.rs`.
- The manager serves one request at a time per service, so parallel calls queue. The `SharedHost` borrow is released before the provider runs and must stay so, since the provider may wait. `Cache::forget_compiles` drops every compile.
- Tests: `crates/jaic-cli/tests/compile_time_services.rs`, `stdlib/Extensions/Service/tests/call.jai`, and `crates/jai-language-server/tests/compile_time_services.rs` (skipped without a built `jaic`).
