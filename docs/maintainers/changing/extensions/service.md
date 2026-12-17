# Changing Compile-time services

Notes for changing the code behind [Compile-time services](../../../extensions/service.md).

- New status: add it to `ServiceStatus` (`service.rs`), `Status` (`module.jai`) and the table above. `read_answer` rejects unknown statuses, and a service may never send `PENDING`.
- Limits live in `ServiceConfig`. Native builds use the default and jailsp builds its own in `native_environment`. Neither reads `jacket.toml`.
- Editor timings: constants at the top of `services.rs` and `SERVICE_POLL` in `main.rs`.
- The manager serves one request at a time per service, so parallel calls queue. The `SharedHost` borrow is released before the provider runs and must stay so, since the provider may wait. `Cache::forget_compiles` drops every compile.
- Tests: `crates/jaic-cli/tests/compile_time_services.rs`, `stdlib/Extensions/Service/tests/call.jai`, and `crates/jai-language-server/tests/compile_time_services.rs` (skipped without a built `jaic`).
