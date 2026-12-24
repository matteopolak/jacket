# A debugger that understands Jai: design

Design only, no product code. Compiler tried: commit `12d5a83d2`; on Windows, release 0.47.0.

## Decisions for the owner

**Decided 2026-12-24: the recommended choice on all six.** Build on lldb. Fix the debug information first, as its own step. Linux and macOS first, while Windows keeps cdb and Visual Studio with our visualizers. Use the installed lldb and say how to get it. Expressions call the program's procedures only in the debug console. VS Code first, then `examples/editor`. Building starts after `direct` is the default for debug builds and is not part of the coming release.

**Part of it already exists.** `jaic -debug_compile_time` stops inside `#run`, build scripts and generated code, and VS Code already uses it. What is missing is the same quality for the running program, and one session that covers both.

1. **Do we build on lldb or write our own debugger?**
   - Build on lldb: we write only the Jai part.
   - Write our own: full control, but we must rebuild process control, unwinding and debug-info reading for three systems.
   - *Recommended: build on lldb.*

2. **Do we fix the debug information first, as a step of its own?**
   - Yes: lldb, gdb and cdb all get better at once, with nothing new to install.
   - No: start with the new debugger and work around the gaps in it.
   - *Recommended: yes. Every later step needs it.*

3. **Which systems does the first version support?**
   - Linux and macOS first. Windows keeps cdb and Visual Studio with our visualizers.
   - All three at once.
   - *Recommended: Linux and macOS first. On Windows, lldb showed one stack frame of a `direct` program where cdb showed the whole stack.*

4. **Do we ship lldb with jacket?**
   - Use the lldb that is installed, and say how to get it when there is none.
   - Ship it: about 240 MB more, unpacked, on Linux.
   - *Recommended: use the installed one at first.*

5. **May typing an expression run the program's own procedures?** A call can change the program or hang it.
   - Never.
   - Only in the debug console, where you typed it. Hover and watch only read.
   - Everywhere.
   - *Recommended: only in the debug console.*

6. **Which editor comes first?**
   - VS Code first, then `examples/editor`.
   - Both together.
   - *Recommended: VS Code first. `examples/editor` has no debugger window yet, so it needs a new pane as well.*

Building waits until `direct` is the default for debug builds, as already planned.

## 1. What today's debuggers do

I ran gdb 15, lldb 23 (Linux x64), and cdb and CodeLLDB's lldb 22 (Windows x64). I used small programs and `examples/kvdb` and `examples/metaprogramming`, with LLVM and `direct` unoptimized, and LLVM `-O2`. I only read about RAD Debugger. I did not try Visual Studio, macOS or arm64.

**What works, with both backends.** Breakpoints by line, stepping, backtraces, threads and locals. `string`, arrays, `Table`, `Any` and enums show well with our visualizers. A breakpoint in a polymorph stops in every instance (cdb needs the name instead of the line). A breakpoint follows a reloaded library to its new copy (I). Stepping goes into `#code` bodies and macros of the same file, at the right lines (B).

**What falls short.** The letters point to the appendix.

| Topic | What happens |
| --- | --- |
| Macro from another file | A breakpoint in it never stops. With two files called `module.jai`, it lands in the wrong one (A) |
| Any macro | It has no stack frame, so "step over" walks through its body. Its parameters are not shown (B) |
| `#insert` of text | Three statements are one stop, and the text is never shown (C) |
| `for` over your own type | `it` and `it_index` are not shown (A) |
| Tagged unions, unnamed unions | Only the tag is shown. The values are missing (D) |
| `using` | `door.id` fails. `door.entity.id` works (D) |
| Overloads | `area(a)` is "ambiguous" (D) |
| Calls | `add(2,3)` prints nothing in lldb and `void` in gdb (E) |
| Operators | `a + a` crashes inside the call in lldb. gdb and cdb refuse it (E) |
| `context`, temporary storage | The name `context` is unknown (D). A copy in a local shows |
| Containers | `list[1]` fails in lldb but works in cdb. `ages["ada"]` fails in lldb (D) |
| Locals not reached yet | They are listed with leftover bytes as values (A) |
| `-O2` | Values are often missing. In the small macro program no breakpoint in or near a macro could be set (F) |
| Windows | cdb refuses a line that has two copies in one procedure. lldb loses the stack of a `direct` program (G) |

The compile-time debugger steps through macros and generated text well. It has the same gaps for `using`, tagged unions, `context` and calls, and has no arithmetic (H).

## 2. Build on lldb

**Shape.** A new `jacket debug` speaks the Debug Adapter Protocol to the editor. It starts `lldb-dap` and passes on breakpoints, stepping and threads. It answers variables, hover and expressions itself, from memory that `lldb-dap` reads for it. I checked that `lldb-dap` 23 offers memory reads and writes, and read a `Vec` through it.

**Reasons.**
- `jaic-debug` already speaks the protocol (about 1,300 lines).
- `interp/inspect.rs` already formats Jai values (about 1,100 lines), and it reads through a small `Memory` trait. A second implementation of that trait can read a stopped process.
- The alternative, a language plugin inside lldb, needs a type system and an expression evaluator written in lldb's C++.

**Cost and risk by system.**

| | On lldb | Our own |
| --- | --- | --- |
| Linux | Low | ptrace, DWARF, unwinding, x64 and arm64 |
| macOS | Low: Apple's lldb brings its own signed helper. Our programs must not use the hardened runtime without `get-task-allow` | Our debugger needs Apple's debugger entitlement, and a user gets a password prompt |
| Windows | Medium. x64 has the stack problem above. lldb calls its arm64 support experimental. CodeLLDB is x64 only on Windows and warns that PDB support is incomplete | Windows debug API plus a PDB reader |
| Our code (estimate) | 3,000 to 5,000 lines | 30,000 lines or more |

**Others, from their documentation.** RAD Debugger is MIT licensed, but it is alpha, x64 only, and early on Linux. Microsoft's VS Code debugger may only be used with Microsoft's products. I found no page that lets us ship `dbgeng.dll`.

**Licence.** lldb is Apache 2.0 with the LLVM exception, so shipping it is allowed. `libLLVM`, `libclang` and `liblldb` 23 take 154, 64 and 21 MB on Linux x64.

## 3. Compile-time code

**It works today**, and costs the running code nothing when unused. Only the debug form of a procedure holds the `Op::Line` marker that checks for stops, and the interpreter makes that form only when a debugger is attached. Attached, a tight loop took 4.7 times as long as without a debugger.

**One session for both.** `jacket debug` keeps the breakpoints. It sends them first to the compiler and, when the build succeeds, to lldb. The editor sees one session: first the compiler's threads, then the program's. Today VS Code needs two sessions for this (`followWith`).

- A breakpoint in a file is set on both sides, because a procedure can run at both times.
- A breakpoint in generated text uses the address the compile-time debugger already has (file, line, column and a hash of the text). The program's debug information has to carry the same address.
- There is no way back from the program to the compile that made it. "Restart" builds again.

## 4. Expressions in a stopped program

**Stage one only reads.** It extends the evaluator the compile-time debugger has. It adds arithmetic, `using`, tagged unions, `context`, `list[i]` and `table[key]`. Both debuggers share it, and it needs only the debug information.

**Stage two uses the compiler.** The parser reads the expression, and `check_expr` checks it in the scope of the stopped line. That picks the overload, the operator and the polymorph by the language's own rules. The build must record its sources and options, so that the checker sees the same program. If a source has changed since, we say so and stay with stage one.

| Expression | How | Runs code in the program |
| --- | --- | --- |
| Fields, indexes, arithmetic, casts, `Any` | Read memory | No |
| Overload or operator | The checker picks it, then it is called | Yes |
| Macro | The checker expands it. What is left is read or called | Only if it calls something |
| Polymorph with an instance in the program | Call that instance | Yes |
| Procedure that is not in the program | An error that says so. Later the interpreter could run it against the program's memory | No |

**Calls work through lldb** if we pass the hidden `context` first: `add` then returns 5 (E). We pass the `context` of the selected frame, stop on a crash or after a time limit, and restore the registers. Memory the call changed stays changed.

I did not try stage two. Its main risk is matching the checker's state to a program built earlier.

## 5. Steps

Each step is useful by itself. Sizes are estimates of new code without tests.

1. **Better debug information** (section 6). This is the smallest version worth having. About 600 to 1,000 lines. Helps every debugger.
2. **`jacket debug` for VS Code**, over lldb, with stage one expressions. About 2,000 lines.
3. **One session** for compile time and run time. About 700 lines.
4. **Calls, overloads and macros** in the console (stage two). About 1,500 lines, and the least certain.
5. **`examples/editor`**: breakpoints in the margin, stack, variables, console. About 1,500 lines of Jai.
6. **Windows**, after another look at lldb's PDB support, and then hot reload and `-O2`.

## 6. What the debug information lacks

"Both" means LLVM and `direct`.

| Missing | Where | Notes |
| --- | --- | --- |
| Positions in other files' macros and in `#insert` text | Both | The checker records them only when the compile-time debugger is attached (`debugs_virtual`, `debugs_macro_body`) |
| A second file inside one procedure | LLVM | Needs a scope that names the file. `direct` can already do it |
| Generated text itself | Both | Store it beside the program or in it, under the address of section 3 |
| A frame for each macro call | Both | DWARF inlined subroutines, CodeView inline sites. Fixes the stack and "step over" |
| Macro parameters, `it`, `it_index` | Both | |
| Members of unnamed structs and unions, and which tag goes with which member | Both | `describe_debug_type` drops members without a name |
| Which members are `using` | Both | |
| Return types | Both, DWARF and CodeView | lldb and gdb take every procedure for `void` |
| The hidden `context` parameter | Both | |
| Unique names for overloads and polymorphs | `direct` | LLVM has some linkage names. `direct` has none |
| Where a local starts to exist | Both | Stops the leftover values |
| A macro's locals limited to the macro | `direct` | `inner` stays visible after the macro ended |
| Stack of a `direct` program in lldb on Windows | `direct` | cdb reads it, so this may be lldb's fault |

**I tried two of these** in a scratch copy of the compiler. Recording macro positions made a `direct` program stop and step inside another file's macro, and step the three generated statements one by one. The debug sections of `kvdb` grew by about 5%. The LLVM build did not improve, for the reason in the table. A breakpoint on the `#insert` line itself moved to the next line, so that needs care. Describing unnamed members made `shape.box.x` print 5.

## Appendix: experiments

Output is shortened. Paths and addresses are cut.

### A. Macro in another file, `for` over your own type (lldb, `direct`)

```jai
// Shout/module.jai
shout :: (caller := #scope_caller) #expand {
    inner := 41;
    inner += 1;                    // line 3
    caller.total += inner;
}

// main: List has a for_expansion of its own
total := 0;
shout();
for l {
    total += it;                   // line 19
}
text := "abc";
#insert "inserted := total * 2;\ninserted += 1;\ntotal = inserted;\n";
```

```text
(lldb) b module.jai:3
Breakpoint 1: where = libmacro.direct`acquire + 11 at module.jai:3:5
```

`acquire` is in another module's `module.jai`. At line 19:

```text
(s64) total = 42
(s64) inner = 42
(List) l = { items = ([0] = 5, [1] = 0, [2] = 0, [3] = 0)  count = 2 }
(string) text = <unreadable>
(s64) inserted = 100
```

`it` is missing. `text` and `inserted` do not exist yet. gdb: `No symbol "it" in current context.`

With the scratch compiler, `direct`:

```text
Breakpoint 1: 2 locations.
frame #0: main at module.jai:3:5
-> 3   	    inner += 1;
```

### B, C. Stepping (lldb `next`, the same with both backends)

```jai
twice :: (body: Code) #expand {     // line 3
    before := 1;
    #insert body;
    after := 2;
    #insert body;
}
clamp :: (v: int, hi: int) -> int #expand {   // line 10
    result := v;
    if result > hi {
        result = hi;
    }
    return result;
}
work :: (n: int) -> int {           // line 22
    total := n;
    twice(#code {
        total += 1;
        total += 2;
    });
    #insert #run make_fields();     // makes three statements
    total = clamp(total, 50);
    return total;
}
```

```text
next, by line: 23 4 25 26 6 25 26 28 29 11 12 13 15 30
(lldb) bt      frame #0: work(n=5)    frame #1: main
(lldb) p hi    error: use of undeclared identifier 'hi'
```

Line 28 is one stop for three statements. With the scratch compiler, `direct` stops at each statement of the other program's `#insert`: `<#insert ...>:1:1`, `:2:1`, `:3:1`.

### D. Values and names (lldb, `direct`; LLVM is the same)

```jai
Door :: struct { using entity: Entity; open: bool; }
Shape :: union kind: Shape_Kind { .CIRCLE ,, radius: float; .BOX ,, box: Vec; }
area :: (v: Vec) -> float { ... }
area :: (r: float) -> float { ... }
```

```text
(Shape) shape = (kind = BOX)
(Any) any = (Vec) {x = 1.0, y = 2.0}
(lldb) p door.id         error: no member named 'id' in 'Door'
(lldb) p door.entity.id  (s64) 7
(lldb) p shape.box.x     error: no member named 'box' in 'Shape'
(lldb) p area(a)         error: reference to 'area' is ambiguous
(lldb) p list[1]         error: type '[..] s64' does not provide a subscript operator
(lldb) p ages["ada"]     error: no viable overloaded operator[]
(lldb) p context.depth   error: use of undeclared identifier 'context'
```

### E. Calls (both backends)

```text
lldb> p add(2,3)                                          (prints nothing)
lldb> p a + a                                             Expression execution was interrupted: signal SIGSEGV
gdb>  print add(2,3)                                      $1 = void
gdb>  print (long)add(2,3)                                Invalid cast.
gdb>  print a + a                                         Structure has no component named operator+.
lldb> p ((long(*)(void*,long,long))add)((void*)0,2,3)     (long) 5
lldb> p ((long(*)(long,long,void*))add)(2,3,(void*)0)     (long) 3
```

The call that passes a context first gives the right answer. `add` never uses the context, so a null one was enough here.

### F. Optimized (`-O2`, lldb)

In `kvdb`, stopped in `index_put`:

```text
(Store *) store = 0x00007fffffffb060
(string) key = <variable not available>
(string) value = <no location, value may have been optimized out>
```

For the program of B: `Breakpoint 1: no locations (pending).` for each breakpoint in or near a macro.

### G. Windows x64, release 0.47.0

```text
cdb>  bp `macros.jai:25`
Matched: prog!work+0x20
Matched: prog!work+0x3c
Ambiguous symbol error at '`macros.jai:25`'
cdb>  dx door.id       Error: Unable to bind name 'id'
cdb>  dx shape.box     Error: Unable to bind name 'box'
cdb>  dx list[1]       list[1] : 20 [Type: __int64]
cdb>  ?? a + b         Type conflict error
```

Backtrace of a `direct` program at the same stop:

```text
cdb>  00 prog!inspect   01 prog!main   02 prog!__entry_point
lldb> frame #0: prog.exe`inspect at values.jai:41        (the only frame)
```

lldb shows all frames of the LLVM build. Its output ended after `p door.id` on both builds, before `p a + b` answered. I did not find out why. The cdb session ended at `?? a + b`, so overloads and the context were not tried there. lldb ran without our visualizers on Windows.

### H. Compile-time debugger, a similar program inside `#run`

```text
STOP breakpoint  build module.jai:3 <- #run
STOP step        build #insert at ct.jai:19:5, line 1 <- #run
STOP step        build #insert at ct.jai:19:5, line 2 <- #run
door.id        `Door` has no member `id`
shape.box.x    `Shape` has no member `box`
area(a)        `area` is not a variable of this frame
total + 1      cannot read `+ 1` in the expression
context        `context` is not a variable of this frame
```

Inside `shout`, the list of variables had `inner` but not the caller's `total`.

### I. Threads and hot reload (gdb and lldb for reload, lldb for threads, both backends)

A breakpoint in a thread's procedure stopped in thread 2. All threads were listed, with their stacks. A host loaded `hot1.so`, closed it and loaded `hot2.so`, built from the edited file. The breakpoint stopped in both, and `step` was 10 and then 1000. While the old library ran, the debugger showed the edited file, so line 6 showed text the old library does not have.

### Sources read, not run

- [RAD Debugger](https://github.com/EpicGamesExt/raddebugger)
- [lldb: adding a language](https://lldb.llvm.org/resources/addinglanguagesupport.html), [lldb: supported systems](https://lldb.llvm.org/index.html)
- [CodeLLDB on Windows](https://github.com/vadimcn/codelldb/wiki/Windows)
- [gdb news](https://sourceware.org/gdb/news/)
- [Apple: debugging tool entitlement](https://developer.apple.com/documentation/bundleresources/entitlements/com.apple.security.cs.debugger), [Apple forum: hardened runtime and debuggers](https://developer.apple.com/forums/thread/676028)
- [Licence of Microsoft's VS Code C++ tools](https://raw.githubusercontent.com/microsoft/vscode-cpptools/main/RuntimeLicenses/cpptools-LICENSE.txt)
- [Debug Adapter Protocol](https://microsoft.github.io/debug-adapter-protocol/specification)
