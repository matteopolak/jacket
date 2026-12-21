# Maintainer documentation

How the compiler, the standard library and the tools are built, tested and released. The pages for people using Jacket start at the [documentation index](../README.md).

## Compiler

- Overview: [architecture and crates](compiler/architecture.md), [lazy code generation backend](compiler/lazy-backend.md), [project structure](compiler/project.md), [lexicon](compiler/lexicon.md), [prelude selection](compiler/prelude-selection.md), [command-line driver](compiler/command-line-driver.md).
- Front end: [parser](compiler/parser.md), [sema](compiler/sema.md), [module cache](compiler/module-cache.md), [polymorph reporting](compiler/polymorph-reporting.md), [file identity](compiler/file-identity.md), [source positions](compiler/source-positions.md).
- Back end: [IR](compiler/ir.md), [interpreter](compiler/interpreter.md), [interpreter memory model](compiler/interpreter-memory-model.md), [fibers](compiler/fibers.md), [`#asm`](compiler/asm.md), [integer arithmetic](compiler/integer-arithmetic.md), [compile-time limits](../tools/compile-time-limits.md), [compile-time code on the host](compiler/compile-time-host-execution.md), [targets](compiler/targets.md), [toolchain](compiler/toolchain.md), [stack traces](../tools/stack-traces.md), [compile speed](compiler/compile-speed.md).
- Diagnostics and editors: [diagnostics](compiler/diagnostics.md), [doc comments](../tools/doc-comments.md), [language server](compiler/language-server.md), [IDE facts](compiler/ide-facts.md), [note readers](compiler/note-readers.md), [saved configuration](compiler/saved-configuration.md), [surface audit](compiler/audit/README.md).
- [Compiler and stdlib contract](compiler/stdlib-contract.md).

## Native and browser

- [LLVM backend](native/llvm-backend.md), [Cranelift backend](native/cranelift-backend.md), [TPDE backend](native/tpde-backend.md), [direct backend plan](native/direct-backend-plan.md), [direct backend: what exists](native/direct-backend.md), [direct backend: part briefs](native/direct-backend-parts.md), [C ABI](native/c-abi.md), [C++ vtables](native/cpp-vtables.md), [linking](native/native-linking.md), [debug info](../targets/debug-info.md) and [debugger visualizers](../targets/debugger-visualizers.md), [sanitizers](../targets/sanitizers.md), [crash runtime build](native/crash-runtime-build.md).
- [Windows](../targets/windows.md), [Windows console colors](native/windows-console-colors.md).
- [WebAssembly](../targets/wasm-target.md), [per-CPU Linux POSIX bindings](native/linux-cpu-bindings.md), [embedded and freestanding targets](../targets/embedded.md), [bindings for another target](native/bindings-targets.md), [toolchain discovery](../targets/toolchain-discovery.md).
- [Browser bundle](browser-bundle.md).

## Standard library

- [Writing stdlib doc comments](stdlib/doc-comments.md): what each module and item comment says, and how examples are checked. [Code sources](../sources/README.md) cited from those comments.
- [Extensions](../extensions/README.md): one page per module that only Jacket has (Http, Json, Toml, Time, Postgres, UI and the rest).
- Postgres: [overview](../postgres/design.md), [typed queries](../postgres/typed-queries.md), [ORM and COPY](../postgres/orm.md), [schema and diff](../postgres/schema.md), [migrations](../postgres/migrations.md), [managed server](../postgres/managed.md), [conformance and load test](../postgres/conformance.md).
- Writing a module: [API guidelines for Extensions](stdlib/api-guidelines.md).
- Internals: [native layout](stdlib/native-layout.md), [crypto helpers](stdlib/crypto.md).
- [Third-party native libraries](tools/native-libs.md), [C library bindings](tools/native-bindings.md) ([header comment styles](../tools/bindings-comments.md)), [Unicode tables](tools/regex-unicode-tables.md).

## Building and testing

- Workflow: [development](tools/development.md), [argdef](tools/argdef.md), [the environment registry](tools/environment-registry.md), [Rust style](tools/rust-style.md), [testing](tools/testing.md), [test harness](tools/test-harness.md), [tools layout](tools/tools-layout.md), [tools scripts](tools/tools-scripts.md), [CI job selection and wall time](tools/ci-job-selection.md), [action pins](tools/action-pins.md), [pin updates](tools/pin-updates.md), [test data](tools/test-data.md), [scheduled checks](tools/scheduled-checks.md), [LLVM setup](tools/llvm-setup.md), [Linux container](tools/linux-container.md), [the GitHub wiki](tools/wiki.md), [generated images](tools/generated-images.md) ([README captures](../assets/readme/screens.md)).
- Quality: [diagnostic coverage](tools/diagnostic-coverage.md), [stdlib doc gaps](tools/stdlib-doc-gaps.md), [determinism](tools/determinism.md), [metamorphic tests](tools/metamorphic.md), [coverage](tools/coverage.md), [Rust coverage](tools/rust-coverage.md), [sanitizers and Miri](tools/sanitizers.md), [unsafe code](tools/unsafe-code.md), [mutation testing](tools/mutation-testing.md).
- Language server: [project indexing](tools/lsp-project-indexing.md), [inclusion-graph audit](tools/lsp-graph-audit.md), [requests after an edit](tools/lsp-edits.md), [testing: comparison, edit replay and typing sessions](tools/lsp-testing.md).
- Fuzzing: [fuzzing](tools/fuzzing.md) (layout, runner, CI), [stdlib fuzzing](tools/stdlib-fuzzing.md), [language server testing](tools/lsp-testing.md).
- Performance: [benchmarks and profiling](tools/benchmarks.md), [benchmarks on the wiki](tools/wiki-benchmarks.md), [stdlib benchmarks](tools/stdlib-benchmarks.md), [library comparisons](tools/library-comparisons.md), [performance gate](tools/perf-gate.md).
- Conformance: [image codecs](tools/image-conformance.md), [gRPC interoperability](tools/grpc-interop.md).
- Corpus and releases: [upstream corpus](tools/upstream-corpus.md), [bindings corpus](tools/bindings-corpus.md), [dogfood applications](tools/dogfood.md), [releases](tools/releases.md), [release smoke tests](tools/release-smoke.md), [distro smoke tests](tools/distro-smoke.md), [Windows probe](tools/windows-probe.md), [driving the windowed examples](tools/gui-smoke.md), [license](../license.md), [third-party material](../third-party.md).
