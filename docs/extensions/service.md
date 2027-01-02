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

`Service.unknown(message)` ends the compile-time call. In a build that is an error carrying the message. In the editor nothing is reported for it beyond the `unknown-result` diagnostic at the `#run`, and the rest of the file is still checked. Outside compile-time execution, in the playground and in [untrusted workspaces](../editors/workspace-trust.md), `Service.call` answers `.UNAVAILABLE`.

## Limits and restarts

The service runs as `jaic <file> -interp` in the file's folder, using the `jaic` next to the running executable, and a call without one says that none was found. It is restarted when a `.jai` file up to two folders below the service changes, or when `jaic` does. A handler may print: its output goes to standard error, and the last 4 KiB of that is included in failure messages.

| Limit | Value |
| --- | --- |
| Time for a request | 30 seconds |
| Memory for a worker | 1 GiB, past which it exits with code 120 |
| Idle time before a worker stops | 10 minutes |
| Wait before restarting after a crash or timeout | 1 second, doubling to 60 until an answer succeeds |

There are no services on wasm32, which has no processes.

## In the editor

Only [trusted](../editors/workspace-trust.md) workspaces get answers, which are cached by service and request text. A new request waits 50 ms and then answers `.PENDING`, and the file is checked again when the answer arrives. A failed or unavailable request is asked again after 10 seconds.
