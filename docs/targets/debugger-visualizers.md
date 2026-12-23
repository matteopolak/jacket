# Debugger visualizers

To a debugger a Jai `string` is a count and a pointer, and a `Table` is a handful of arrays. The visualizers make LLDB, GDB, Visual Studio, WinDbg and cdb show such values the way Jai writes them. They are in the `debugger` folder of a release, and in `editors/debugger` in a source checkout.

## Loading them

`jacket debugger` prints the line each debugger needs, with the paths of your installation:

```text
LLDB: add to ~/.lldbinit
    command script import /opt/jacket/debugger/jai_lldb.py
GDB: add to ~/.gdbinit
    source /opt/jacket/debugger/jai_gdb.py
Visual Studio, WinDbg, cdb: jaic puts the natvis in every PDB; to load it by hand
    .nvload /opt/jacket/debugger/jai.natvis
```

The command looks for the folder beside the `jacket` executable, so with one you built yourself, import the scripts from the checkout (the command says where they are). On Windows there is nothing to do: a build with debug information puts the natvis file into the PDB, and the debugger loads it with the symbols.

## What you see

Stopped at the end of a `main` that filled in a few variables, LLDB's `frame variable` prints:

```text
(string) name = "hello"
([..] s64) primes = count 2, allocated 8 {
  [0] = 2
  [1] = 3
}
(Any) value = (Point) {x = 3, y = 4}
(Access) access = READ | WRITE
(Table(string, s64, null, null, 70, true)) ages = count 1 {
  ["ada"] = 36
}
(String_Builder) builder = count 8, "built 17"
```

GDB prints the same text, since both sets of scripts share the code that formats it.

| Type | Shown as |
| --- | --- |
| `string` | the text in quotes, with `\n`, `\"` and `\xNN` escapes; the first 1024 bytes and then `...` |
| `[] T`, `[..] T` | the count (and what is allocated), with the elements as children |
| `[N] T` | the debugger's own array display |
| `u8`, `s8` | a number, in LLDB too, which shows a one-byte integer as a character by default |
| `Any` | `(type) value`, decoded through the value's `Type_Info` |
| `Type`, `*Type_Info` and its variants | the address and the Jai name of the type, such as `[..] string` or `(s64, string) -> bool` |
| enums | the member's name, or the number; `enum_flags` as `A \| B`, with unnamed bits in hex and `0` for none |
| `Table` | the count, with each occupied entry as `[key] = value` |
| `String_Builder` | the total length and the text across all its buffers |

natvis can't loop while building a line of text, so on Windows a little less is shown. An `Any` holding a struct or an array shows its address. Enums get the debugger's own display, which spells a value that no member has as the members whose bits it holds, so an unnamed `3` in a plain enum reads `ONE | TWO (0x3)`. A `String_Builder` shows the text of its first buffer, and the others when expanded.

To see the raw layouts again, run `type category disable jai` in LLDB or `disable pretty-printer global jai` in GDB, where `disable pretty-printer global jai;Table` turns off a single printer.

## Requirements

LLDB 18 or newer with Python, GDB with Python, or natvis support in Visual Studio, WinDbg or cdb, and a program built with [debug information](debug-info.md). The jacket options `-natvis` and `use_natvis_compatible_types` are accepted and change nothing, because the names in a PDB are always ones natvis can match.

## How the formatters read a program

The formatters recognise types by the names jacket writes into the debug information (`crates/jaic/src/sema/debug_info.rs`), so a change there has to reach `editors/debugger/`.

- `string` is a struct with `count` and `data`. `[] T` is a struct of that name with the same two, and `[..] T` adds `allocated` and `allocator`.
- `Type` is a typedef of `*Type_Info`, since a `Type` value at run time is the address of its `Type_Info`.
- A struct declared inside another is named with its owner, `Table(string, s64, null, null, 70, true)::Entry`. CodeView debuggers find structs by name, so without the owner the entries of two tables would be taken for each other.
- An `enum_flags` enum's base type is a typedef such as `enum_flags u16`. Nothing else in DWARF says an enum is a set of flags, and the member values can't: `enum u8 { ZERO; ONE; TWO; }` and a flags enum with `A :: 1; B :: 2;` look alike, but 3 means `A | B` only in the second.
- CodeView names have to be C++ names for natvis to match them, so `[] T` is `jai::Array_View<T>`, `[..] T` is `jai::Resizable_Array<T>`, `[N] T` inside a name is `jai::Fixed_Array<T,N>`, a procedure type is `jai::Procedure` and a polymorph such as `Table(K, V)` is `Table<K,V>`. DWARF keeps the Jai names.

`Any`, `Type` and `*Type_Info` are decoded from the program's own `Type_Info` records at the 64-bit offsets of `stdlib/prelude/reflection.jai`. A program only describes the `Type_Info` structs it uses, so the offsets are written into `jai_values.py` and `jai.natvis`. The `jai-check-layouts` command, in LLDB and GDB, compares them with the debug information of a program that uses them all, as the tests do with `tests/compiler/native/visualizers/main.jai`. With `JACKET_TEST_REQUIRE_DEBUGGERS` set, those tests fail instead of skipping when a debugger is missing.
