# Public-language contract fixtures

These original fixtures turn the language guide's demonstrated rules into small regression cases. They are independent of the supplied tutorial source and do not contain copied tutorial bodies.

`manifest.json` lists the cases. `crates/jaic-cli/tests/language_contracts.rs` runs every row with the `jaic` it builds:

```sh
cargo nextest run -p jaic-cli --test integration language_contracts
```

A row's `mode` says how the case runs:

- `interp`: `-interp`; it must exit 0 and print `expected_stdout` exactly.
- `check`: `-check` must pass.
- `check_error`: `-check` must fail with `expected_stderr_contains` in its diagnostics.
- `native`: the program is built and run; it must exit 0 and print `expected_stdout`.

`flags` adds jaic flags to a row. `modules/` is an import folder for every row, and a case's own `modules/` folder is found beside its `main.jai`.

## Coverage

The manifest covers declarations and conversions, ranges and iteration, defaults and named arguments, `defer`, file/module/export scopes, independent `#load` scopes, filtered imports, module and aggregate `using,map`, module parameter identity, polymorphism, `#run`/`#assert`/`#if`, macro expansion, `#insert`, `operator *[]` receivers, an Android target triple, and LINK-style linker arguments on Windows.

The fixtures intentionally do not assert unresolved behavior such as merging overload sets from multiple filtered imports, module-import name mapping, Runtime_Support instance identity, evaluation order for side-effecting arguments, or ambiguous/reversed range boundaries. The guide remains the contract for these undecided edges; add a fixture only when an observable rule is evidenced.
