# Changing Workspace trust

Notes for changing the code behind [Workspace trust](../../../editors/workspace-trust.md).

- Every way of running compile-time code ends in `Compiler::call_thunk` (`crates/jaic/src/sema/consteval.rs`). When `IdeFacts::untrusted` is set (only the language server sets it), `call_thunk` returns a `DiagnosticKind::Untrusted` error before touching the interpreter. A new way to run compile-time code must go through `call_thunk` (or check `ide.untrusted` itself). Don't add a second interpreter entry point.
- `semantic::known` drops `Untrusted` errors. The stand-in types are in `sema/stmt.rs`. `Session::compile_inputs` compiles a metaprogram's file as its own root. `Session::set_trusted` clears the semantic compile cache and bumps the generation.
- A new editor client sends `initializationOptions.trusted` from its host's trust state and `jai/setTrusted` on a grant.
- A new setting that names an executable, library or download source goes in `restrictedConfigurations`. `test/unit/manifest.test.ts` fails if a new `*.path` setting isn't restricted.
- Tests: `crates/jai-language-server/tests/workspace_trust.rs`, `editors/vscode/test/unit/manifest.test.ts`, `editors/nvim/tests/config_spec.lua`.

The feature uses `jaic` (`sema/consteval.rs`, `ide.rs`, `sema/stmt.rs`), `crates/jai-language-server` (`semantic.rs`, `session.rs`, `protocol.rs`) and VS Code's workspace trust API. VS Code declares `capabilities.untrustedWorkspaces` as `limited`, with `restrictedConfigurations` listing the settings above.
