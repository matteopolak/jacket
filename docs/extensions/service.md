# Compile-time services

A service is a long-lived Jai program that compile-time code can query, for state too slow to rebuild on every `#run`, such as a database connection used to learn a query's column types. The compiler starts it on the first call and keeps it running, and in the editor a slow answer never blocks a keystroke. The service side calls `Service.serve` with a handler:

```jai no_run
#import "Basic";
#import "String";
Service :: #import "Extensions/Service";

main :: () {
    Service.serve((request: string) -> (Service.Status, string) {
        return .OK, to_upper_copy(request);
    });
}
```

Saved as `service.jai` beside this program, which passes an absolute path built from `#filepath`, it prints `HELLO` both at compile time and at run time:

```jai fragment
#import "Basic";
Service :: #import "Extensions/Service";

SERVICE :: #run tprint("%service.jai", #filepath);

ANSWER :: #run -> string {
    status, reply := Service.call(SERVICE, "hello");
    if status != .OK  Service.unknown(reply);     // pending, unavailable or failed
    return reply;
};

main :: () {
    print("%\n", ANSWER);
}
```

| `Status` | Meaning |
| --- | --- |
| `.OK` | `reply` is the answer |
| `.PENDING` | editor only, the answer isn't in yet: `Service.unknown(...)` |
| `.UNAVAILABLE` | no service here (no `jaic`, a sandbox, or the service said so): `Service.unknown(reply)` |
| `.FAILED` | it crashed, timed out, ran out of memory or errored: report `reply` as an error |

`Service.unknown(message)` ends the compile-time call, which in a build is an error carrying the message and in the editor reports nothing while checking continues, as the `unknown-result` diagnostic at the `#run` that, like `Untrusted`, drops the error and checks the rest of the file. Outside compile-time execution, in the playground and in untrusted workspaces, `Service.call` answers `.UNAVAILABLE`.

## Limits and restarts

The service runs as `jaic <file> -interp` in the file's folder, using the `jaic` next to the executable (following symlinks), and without one the call says none was found. Each request has 30 seconds, each worker gets `JAIC_MEMORY_LIMIT=1G` (exit code 120 reports "used more than 1024 MiB"), idle workers stop after 10 minutes and after a crash or timeout there's a 1 second wait before restarting, doubling to 60 seconds and reset by a good answer. Failure messages include the last 4 KiB of the service's stderr. A fingerprint of the `.jai` files up to two folders below the service, with `jaic` itself, is checked at most once a second, and a change restarts the worker. wasm32 has no processes, so no services.

In the editor only trusted compiles get answers, which are cached by service and request text. A new request waits 50 ms then answers `.PENDING`, failed and unavailable ones are asked again after 10 seconds, the message loop polls every 25 ms while anything is pending and an arriving answer drops the cached compiles and republishes open files.

## How calls are routed

`Service.call` runs the `#compiler` hook `compile_time_service` (`interp/calls.rs`), which passes the request to `Host::service` and copies the reply into interpreter memory. Native builds use the process-wide `Services::global()` (`crates/jaic/src/service.rs`), one manager thread per service file starting its worker on the first job, and the language server's sandbox host answers through an optional `ServiceProvider`, `EditorServices` (`crates/jai-language-server/src/services.rs`). Frames on the wire are an 8-byte little-endian length and bytes, an answer starting with a status byte. `serve` moves answers to a copy of stdout and points stdout at stderr, so a handler's output can't corrupt a frame and ends up in the stderr tail kept for crash messages, and `unknown` traps with `TrapKind::Unknown`.
