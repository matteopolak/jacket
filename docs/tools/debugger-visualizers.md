# Debugger visualizers

The visualizers make LLDB, GDB, Visual Studio, WinDbg and cdb show Jai values the way Jai writes them: `string` as text, arrays as their elements, `Any` as `(type) value`, `Type` as the type's name, `enum_flags` as `A | B`, `Table` as its entries and `String_Builder` as its text. The formatters live in `editors/debugger/` and ship in the release archive's `debugger/` folder.

## Loading them

`jacket debugger` prints the line each debugger needs, with this installation's paths:

```
$ jacket debugger
LLDB: add to ~/.lldbinit
    command script import /opt/jacket/debugger/jai_lldb.py
GDB: add to ~/.gdbinit
    source /opt/jacket/debugger/jai_gdb.py
Visual Studio, WinDbg, cdb: jaic puts the natvis in every PDB; to load it by hand
    .nvload /opt/jacket/debugger/jai.natvis
```

On Windows nothing needs loading. When `jaic` links with debug information for an MSVC target, it passes `/NATVIS:jai.natvis` (the file is built into `jaic`). The PDB then carries the visualizers, and Visual Studio, WinDbg and cdb load them with the symbols.

To see the raw layouts again, run `type category disable jai` in LLDB or `disable pretty-printer global jai` in GDB. In GDB, `disable pretty-printer global jai;Table` turns off one printer.

## What they show

LLDB, at a breakpoint in `tests/compiler/native/visualizers/main.jai` (the full text is `lldb.txt` beside it):

```
(string) slice = "hel"
([..] string) names = count 2, allocated 8 {
  [0] = "ab"
  [1] = "cde"
}
(Any) any_point = (Point) {x = 3, y = 4}
(Step) step = 3
(Small) small = A | B
(Access) odd_access = READ | 0x8
(Type) some_type = 0x… [] string
(Table(string, s64, null, null, 70, true)) table = count 2 {
  ["two"] = 2
  ["one"] = 1
}
(String_Builder) builder = count 8, "built 17"
```

| Type | Shown as |
| --- | --- |
| `string` | the text in quotes, with `\n`, `\"` and `\xNN` escapes; the first 1024 bytes, then `...` |
| `[] T`, `[..] T` | `count N` (and `allocated N`), with the elements as children |
| `[N] T` | the debugger's own array display |
| `Any` | `(type) value`, decoded through the value's `Type_Info`; structs as `{x = 3, y = 4}` |
| `Type`, `*Type_Info`, `*Type_Info_Struct`, ... | the address and the Jai name of the type described (`[..] string`, `*Point`, `(s64, string) -> bool`) |
| enums | the member's name, or the number; `enum_flags` as `A | B`, unnamed bits in hex, no bits as `0` |
| `Table(K, V, ...)` | `count N`, with occupied entries as children `[key] = value` |
| `String_Builder` | the total length and the text across every buffer |

`jai-check-layouts` (LLDB and GDB) compares the `Type_Info` offsets the formatters read with the program's debug information and prints `jai layouts: ok (11 structs)`.

The natvis shows less than the Python formatters, because natvis expressions cannot loop in a display string:

- An `Any` holding a struct or array shows its address.
- Enums use the debugger's own display. It shows a value that no member has as the members whose bits it holds (`READ | EXEC (0x5)`), for every enum. A plain enum's unnamed `3` reads `ONE | TWO (0x3)`.
- A `String_Builder` shows the text of its first buffer, with every buffer listed when expanded.

## Settings

- `JACKET_TEST_REQUIRE_DEBUGGERS`: makes missing debuggers fail the tests instead of skipping them.
- `-no_debug_info` leaves out the PDB, and with it the natvis.
- `use_natvis_compatible_types` and `-natvis` are accepted and change nothing, because CodeView names are always the natvis-compatible ones.

## Requirements

LLDB with Python (LLDB 18 or newer; `--recognizer-function` picks out Jai enums), GDB with Python, and natvis support in Visual Studio, WinDbg or cdb. Related: [debug info](../native/debug-info.md), [Cranelift backend](../native/cranelift-backend.md), [reflection](../metaprogramming/reflection-and-type-info.md).

## How the formatters read debug information

The formatters match the type names that `jaic` writes into the debug information (`crates/jaic/src/sema/debug_info.rs`):

- `string` is a struct `{count, data}`; `[] T` is a struct named `[] T` with `count` and `data`; `[..] T` adds `allocated` and `allocator`.
- `Type` is a typedef of `*Type_Info`: a `Type` value at run time is its `Type_Info`'s address.
- A struct declared in another's body sits inside its owner. Debuggers name it `Table(string, s64, null, null, 70, true)::Entry`, and a name that contains it spells it that way (`[] Table(string, s64, null, null, 70, true)::Entry`). Every `Table` has its own `Entry`. CodeView debuggers find a struct by its name, so without the owner two tables' entries would be taken for each other.
- An `enum_flags` enum's underlying type is a typedef named `enum_flags u16` (for a `u16` base) over the integer type. Nothing else in DWARF says an enum is a set of flags, and the values cannot. `Step :: enum u8 {ZERO; ONE; TWO;}` and `Small :: enum_flags u8 {NONE :: 0; A :: 1; B :: 2;}` have the same members, but 3 is `A | B` only in `Small`.
- In CodeView, names that are not C++ names are written as templates, because natvis matches C++ type names (`crates/jaic-native/src/codeview_names.rs`, shared by both backends). DWARF keeps the Jai names.
  - `[] T` is `jai::Array_View<T>`.
  - `[..] T` is `jai::Resizable_Array<T>`.
  - `[N] T` inside a name is `jai::Fixed_Array<T,N>`.
  - A polymorph `Table(K, V, ...)` is `Table<K,V,...>`.
  - A procedure type is `jai::Procedure`.
  - The `jai::` namespace keeps these apart from the program's own structs, since no Jai name contains `::`.

`Any`, `Type` and `*Type_Info` are decoded from the program's own `Type_Info` records, read from memory at the 64-bit offsets of `stdlib/prelude/reflection.jai`. A program's debug information only describes the `Type_Info_` structs it uses. So the offsets are constants in `jai_values.py` (`LAYOUTS`) and in `jai.natvis`, and the tests check them against a program that uses every one.

`jai_values.py` holds everything both Python debuggers share: the `Type_Info` decoder, the enum rule and string quoting. `jai_lldb.py` and `jai_gdb.py` only adapt it to each debugger's API, so LLDB and GDB print the same text.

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

To check GDB or Linux LLDB on a Mac, build the fixture for `aarch64-unknown-linux-gnu` (`jacket toolchain add aarch64-unknown-linux-gnu` first) and run the debugger in an arm64 Ubuntu container ([Linux container](linux-container.md)) with `apt-get install gdb lldb`.

## Changing it

- A new type: a function in `jai_values.py` if it reads memory, then a summary or provider in `jai_lldb.py` (registered in `__lldb_init_module`), a printer in `jai_gdb.py` (`JaiPrinter.__call__` and its subprinter names) and a `<Type>` in `jai.natvis`. Add a local of that type to the fixture before the stop line and rewrite the goldens; read the new text before accepting it.
- A changed name in the debug information (`describe_debug_type`) or in `codeview_name` needs the matching pattern changed in all three files.
- A changed `Type_Info` layout in `stdlib/prelude/reflection.jai`: update `LAYOUTS` and the offsets in `jai.natvis`. `jai-check-layouts` in the LLDB and GDB goldens fails until they agree.
- The scripts run in the debugger's own Python: keep them to the standard library, and to the LLDB API of LLDB 18 and the GDB API of GDB 12.
