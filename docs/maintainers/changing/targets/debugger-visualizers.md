# Changing Debugger visualizers

Notes for changing the code behind [Debugger visualizers](../../../targets/debugger-visualizers.md).

## Making a change

- A new type: a function in `jai_values.py` if it reads memory, then a summary or provider in `jai_lldb.py` (registered in `__lldb_init_module`), a printer in `jai_gdb.py` (`JaiPrinter.__call__` and its subprinter names) and a `<Type>` in `jai.natvis`. Add a local of that type to the fixture before the stop line and rewrite the goldens; read the new text before accepting it.
- A changed name in the debug information (`describe_debug_type`) or in `codeview_name` needs the matching pattern changed in all three files.
- A changed `Type_Info` layout in `stdlib/prelude/reflection.jai`: update `LAYOUTS` and the offsets in `jai.natvis`. `jai-check-layouts` in the LLDB and GDB goldens fails until they agree.
- The scripts run in the debugger's own Python: keep them to the standard library, and to the LLDB API of LLDB 18 and the GDB API of GDB 12.

## Tests

`crates/jaic-cli/tests/visualizers.rs` builds the fixture `tests/compiler/native/visualizers/main.jai` at `-O0` with every backend. That is LLVM and Cranelift, but only LLVM for cdb, since Cranelift writes DWARF only. The test stops at the line marked `// stop here` in a real debugger with the visualizers loaded, prints every local and compares the text with a golden file beside the fixture:

| Test | Host | Golden |
| --- | --- | --- |
| `lldb_formatters` | macOS, Linux | `lldb.txt` |
| `gdb_pretty_printers` | Linux | `gdb.txt` |
| `cdb_natvis` | Windows; once with `.nvload`, once with only the PDB's copy | `cdb.txt` |

```sh
tools/dev/cargo-slot nextest run -p jaic-cli --test visualizers
INSTA_UPDATE=always tools/dev/cargo-slot nextest run -p jaic-cli --test visualizers   # rewrite the goldens
```

Addresses print as `0x…`. A test whose debugger is missing, or cannot run a program (lldb on macOS without debugging permission), skips with a note saying how to install it. `JACKET_TEST_REQUIRE_DEBUGGERS=1` makes it fail instead. These CI legs set it:

- `compiler (ubuntu-24.04)` and `compiler (macos-15)`, on their first Rust shard. The step is "Debugger visualizers", which installs `gdb` and `lldb` on Linux.
- `jaic on Windows`, step "Debugger visualizers (cdb)", with cdb from the runner's Windows SDK.

To check GDB or Linux LLDB on a Mac, build the fixture for `aarch64-unknown-linux-gnu` (`jacket toolchain add aarch64-unknown-linux-gnu` first) and run the debugger in an arm64 Ubuntu container ([Linux container](../../tools/linux-container.md)) with `apt-get install gdb lldb`.
