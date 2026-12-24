# Bugs found by the hunt and not fixed

A report, not to be merged. One section per area, as its hunter left it on 2026-12-24. The review of the fixes is still going on, so some of these are fixed since; the serious ones of the graphics and language server sections have an owner.


---

# Area: native, random-programs and review

# Bugs found by the hunt and not fixed; owner questions
## native (archived; branch cloud/hunt/native 384a29667, 8 fixes with review 1)
- A static library output named "alpha" on Linux/macOS is written as `alpha`, so `#library "alpha"` can't find it. QUESTION: alpha.a (recommended, first name #library looks for), libalpha.a, or keep + document. Repro: meta.jai with STATIC_LIBRARY, output_executable_name="alpha"; use.jai with `lib :: #library,no_dll "alpha"`.
- `jaic a.jai -exe o -linker /bin/true` exits 0 and reports an output that doesn't exist (a.jai: `main :: () {}`).
- `-codegen_units 0` builds as 1; `-codegen_units 4 -backend direct` ignored silently. QUESTION: 0 = error or automatic like -j 0?
- coverage runtime source has a predictable name in the shared temp folder (no repro).
- not covered: jaic-llvm lowering/partition mostly, object, dwarf, codeview, backend, toolchain; no Windows/macOS runs.
- fiber_init on the running fiber not caught in the interpreter (documented misuse)
- (being fixed) ifx over multi-value calls: decided to pass all values through (corpus: creikey--fastcord relies on it)
## random-programs (archived; cloud/hunt/random-programs, 2 tool commits with review 1)
- none unfixed; 900 feature programs agree on 10 backends/targets. QUESTION (not urgent): `x := f()` with a void f compiles (x: void): keep (my recommendation: generic code relies on it) or refuse?
## programs-games (still finishing; cloud/hunt/programs-games)
- QUESTION: `jacket new x && cd x && jacket dep add raylib` fails "not a git repository". (a) jacket new runs git init unless inside a repo (recommended) (b) dep add works without git (c) keep.
- enum_flags to a bool parameter gives no help; Args unknown-note error points into stdlib; debuggers `p player.position` fails through `using body: Body`; `^Thing` gives no hint about `*Thing`.
## syntax (archived)
- QUESTION: an ordinary string that spans lines in a CRLF file holds \r\n: make it \n like here-strings (recommended: same program on every checkout) or keep the bytes?
## review session
- QUESTION: `BX :: 220; x: s8 = 3; x + BX` gives -33: should a decimal constant widen as the literal does ((a) yes, then `COUNT :: 40000; c: s16 = COUNT` is an error; can break public code) or (b) keep. Commit 3a3d5eeab.
- get_last_token wrong after reading TOKEN_WINDOW ahead: fix changes public field Lexer.tokens. Unfixed.
- Linker that writes no output and exits 0: `jaic a.jai -exe o -linker /bin/true` exits 0. Needs link to private name + rename.
- (games) loading a texture before set_render_target returns false with no message. No docs for Simp, Window_Creation, Input.
- QUESTION: where do docs for Simp, Window_Creation and Input go: (a) a docs/book chapter "Windows and drawing" (recommended), (b) pages beside the Extensions docs, (c) doc comments and examples only.


---

# Area: build-programs

# Unfixed bugs: modules, workspaces and build programs

## Code nodes lose names and types after compile-time output (medium: wrong results)

```jai
#import "Basic";
#import "Compiler";

show :: (code: Code) {
    root, expressions := compiler_get_nodes(code);
    for expressions if it.kind == .IDENT {
        ident := cast(*Code_Ident) it;
        print("% typed=% declared=%\n", ident.name, it.type != null, ident.resolved_declaration != null);
    }
}

x := 1;

#run {
    show(#code x + 1);
    show(#code x + 2);
}

main :: () {}
```

`jaic nodes.jai -check` prints `x typed=true declared=true`, then `x typed=false declared=false`. Both lines should say `true`. Once a `#run` has had an observable effect, such as a `print`, the nodes are built without the compiler (`build/engine.rs`, `code_nodes`).

## An invalid build option value reports an internal error (low: diagnostic)

```jai
#import "Basic";
#import "Compiler";

#run {
    options := get_build_options();
    options.cast_bounds_check = xx 3;
    set_build_options(options);
}

main :: () {}
```

It fails with `internal: CastBoundsCheck has no value 3`. It should name the field `cast_bounds_check` and not say `internal`. The message comes from `set_number` in `crates/jaic/src/build/registry.rs`.

## `+Plugin` errors point into generated code (low: diagnostic)

The program is `main :: () {}` in `m.jai`.

- `jaic m.jai +Check bogus` reports `plugin has options but no init hook` at `<added string 1>`. It should name `Check` and the option.
- `jaic m.jai +Nope` reports `module-not` at `__plugin_0 :: #import "Nope";`. It should name the `+Nope` argument.
- `jaic m.jai +Basic` reports ``module `Basic` has no exported member `get_plugin` `` and suggests editing the generated file. It should say that `Basic` is not a plugin.

The generated metaprogram is in `crates/jaic/src/build/plugin_program.rs`.

## Not looked at

- `add_data_segment`, custom link commands and `compiler_custom_link_command_is_complete`.
- `Program_Print` of `#this`, `#library`, `#foreign`, `#elsewhere`, `using` forms, `#modify`, enum `#specified`, `#import` and `#load` nodes.
- The `Default_Metaprogram`, `Minimal_Metaprogram` and `Compile_Time` modules in depth, and `Metaprogram_Plugins` option parsing.
- `remap_import`, `compiler_make_procedure_live`, `compiler_set_type_info_flags`, `compiler_get_struct_location`.


---

# Area: control-flow

# Control flow, casts and constants
Fixed 7 (cloud/hunt/control-flow 255e5f8a9). No confirmed bug left unfixed.
## Questions
- `for cast(u16) 3..5` gives `it` s64, but `for 3..cast(u16) 5` gives u16: should an untyped end take the start's type (recommended), or stay?
- `#if X #through;` inside a case did nothing and is an error on the branch: keep the error, or let it fall through when the branch is taken (recommended if a public project uses it)?
## Not looked at
#asm, SIMD, direct, interpreter, consteval, C ABI, Cranelift; Windows and macOS.


---

# Area: formats

# Unfixed bugs: text and data formats

Each was seen with the program shown. Severity: high (crash or unbounded work on input), medium, low.

## 1. Printing a struct that holds a view of itself crashes (medium)

```jai
#import "Basic";
Node :: struct { kids: [] Node; }
main :: () {
    n: Node;
    n.kids = .{1, *n};
    print("%\n", n);
}
```

Happens: segmentation fault from unbounded recursion. Should: stop and write `...`. Needs a decision (question 1).

## 2. `to_json` on a cyclic pointer structure crashes (medium)

```jai
#import "Basic";
Json :: #import "Extensions/Json";
Node :: struct { a: *Node; }
main :: () {
    n: Node;
    n.a = *n;
    s := Json.to_json(n, pretty = false);
    print("%\n", s.count);
}
```

Happens: segmentation fault. Should: fail with an error, as `to_toml` does at its depth limit. Needs a decision (question 2).

## 3. glTF load time grows with accessors that share bytes (high for untrusted files)

```jai
#import "Basic";
#import "String";
#import "Extensions/Gltf";
#import "Base64";
main :: () {
    data := NewArray(1000000, u8);
    b: String_Builder;
    print_to_builder(*b, "{\"asset\":{\"version\":\"2.0\"},\"buffers\":[{\"byteLength\":1000000,\"uri\":\"data:application/octet-stream;base64,%\"}],\"bufferViews\":[{\"buffer\":0,\"byteLength\":1000000}],\"accessors\":[", base64_encode(string.{data.count, data.data}));
    for 0..999 { if it append(*b, ","); append(*b, "{\"bufferView\":0,\"componentType\":5121,\"count\":1000000,\"type\":\"SCALAR\"}"); }
    append(*b, "]}");
    _, e := gltf_load(builder_to_string(*b));
    print("%\n", e.kind);
}
```

Happens: a 1.4 MB document takes many seconds, growing with the accessor count. Should: bound the work. Needs a decision (question 3).

## 4. Typed TOML decoding applies `max_depth` loosely to ignored keys (low)

```jai
#import "Basic";
#import "Extensions/Toml";
E :: struct {}
main :: () {
    o: Toml_Options;
    o.max_depth = 3;
    _, a := parse_toml("[a.b]\nc.d = 1\n", o);
    _, b := from_toml(E, "[a.b]\nc.d = 1\n", o);
    print("% %\n", a.kind, b.kind);
}
```

Happens: `LIMIT NONE`. Should: both `LIMIT`. Very deep input still returns `LIMIT` on every path.

## 5. Archive cannot read back its own very compressible output (medium)

```jai
#import "Basic";
A :: #import "Extensions/Archive";
main :: () {
    zeros := NewArray(4 << 20, u8);
    bytes := A.encode_archive(A.Archive_Item.[.{name = "z", data = zeros, method = .DEFLATE}], .ZIP);
    _, e := A.read_archive(bytes);
    print("% %\n", e.kind, e.message);
}
```

Happens: `LIMIT compression ratio limit`; DEFLATE reaches about 1032:1 and `max_ratio` is 1000. `.TAR_GZIP` fails the same way. Needs a decision (question 4).

## 6. Subtitles cannot be freed by a program (low, leak)

```jai
#import "Basic";
S :: #import "Subtitles";
main :: () {
    ok, s := S.parse_subtitles("[1]\n: x\n= A 1\nhi\n", "x");
    S.release_subtitles(*s);
}
```

Happens: `parse_subtitles` and `release_subtitles` are module-private (the compile warns), while the doc comment of `Subtitles` says "Free it with `free`", and there is no such `free`. Needs a decision (question 5).

## 7. Loaders refuse common variants (low, decisions)

- `get_wav_header` refuses `WAVE_FORMAT_EXTENSIBLE`, which `ffmpeg -c:a pcm_s24le` writes.
- `gltf_load` refuses `KHR_mesh_quantization` (sample MeshoptCubeTest) and a meshopt fallback buffer with no `uri`.
- ZIP writing ignores `Archive_Item.mtime` (entries are dated 1980) and reading gives 0.
- `parse_arguments` refuses `-5` as a positional value unless it follows `--`.
- `calendar_to_apollo` returns zero for 1969-12-31 23:59:59 UTC, because libc's `-1` also means failure; `Basic/tests/calendar-native.jai` asserts it.

# Not looked at

- Jai_Format, Testing, Fuzz: the hunt was stopped before its summary; the longer sanitizer runs of the fuzz targets are not reported.
- Terminal insert and delete line keep the cursor column (seen in the code, not confirmed).
- `Vt` with `c1` on may read UTF-8 continuation bytes in a window title as controls (seen in the code, not confirmed).
- Args help column widths and zsh completion escaping (seen in the code, not confirmed); zsh, fish and PowerShell completions not run.
- lz4 and xxHash bindings against their C libraries; HMAC, HKDF, PBKDF2.
- `stb_*`, `stb_vorbis`, `pl_mpeg` tests and fuzzing; `Ico_File` beyond reading.
- `Print_Color` (read, not run); `float16` and `float128` printing; compile-time round trips.
- Windows and macOS behaviour.

# Questions

1. Printing a self-containing value: stop at a depth and write `...`, track visited values, or document it?
2. `to_json` on cycles: a depth limit that returns an error, or document it as the caller's error?
3. glTF: cap total accessor elements with a new option, walk identical accessors once, or leave it?
4. Archive ratio limit: raise the default to 1032 or more, apply it only above some size, or document it?
5. Subtitles: export a release procedure (new API outside `Extensions`), or only correct the comment?


---

# Area: graphics

# Confirmed bugs that are not fixed

Each was reproduced with a program. UI snippets run headless: `#import "Basic"; #import "Extensions/UI"; #import "Input";` plus the lines shown inside `main`.

## Serious

### The editor example discards unsaved changes when its window is closed
Edit a file in `examples/editor`, close the window. Happens: it quits and the edit is lost (`examples/editor/main.jai` has no close veto; `Extensions/UI/windows.jai` always quits for the main window). Should: ask, or keep the text. Needs a decision (below).

### The editor example overwrites a file that changed on disk
Open a file, type, change the file from a shell, save. Happens: the outside change is gone without a word (`save_document` does not check the disk). Should: warn first. Needs a decision.

### A read-only text editor is changed by Ctrl+Z and Ctrl+Y
```jai
ui := headless(); edit: Text_Edit;
set_contents(*edit, ""); insert_text(*edit, "log line\n");
handle_key(*ui, *edit, .{ kind = .KEY, key = cast(Key_Code) #char "Z", mods = .{ ctrl = true } }, .{}, .{ read_only = true }, 10);
print("'%'\n", contents(*edit)); // prints '', should print the line
```
Cause: `text_edit.jai` undo and redo do not check `read_only` (cut and paste do).

### Copying after the terminal widget shrank during a drag aborts the program
```jai
Term :: #import "Extensions/Terminal";
session: Term.Session; session.grid = Term.make_grid(80, 24);
ui := headless(.{ width = 700, height = 500 });
mount(*ui, *session, (s: *Term.Session) { terminal_view(s); });
for 0..20 { ui.now = next_wake(*ui); frame(*ui); }
node := find_label(*ui, "terminal");
send_mouse_move(*ui, node.rect.x + node.rect.w - 20, node.rect.y + node.rect.h - 20); frame(*ui);
send_mouse_down(*ui); frame(*ui);
resize(*ui, 200, 100); for 0..20 { ui.now = next_wake(*ui); frame(*ui); }
send_mouse_move(*ui, 20, 20); frame(*ui);
Term.selected_text(*session); // array bounds check failed
```
Cause: `terminal_view.jai` keeps `press_cell` from the old grid size.

### `seek` hangs on a FIFO
`mkdir d; mkfifo d/fifo; seek needle d` never returns (`examples/seek/search/walk.jai` searches files that are not regular). Should: skip it.

### The chat client quits silently on a long line
Type a line over about 1020 bytes. Happens: the client resets the terminal and exits (`examples/chat/chat/client.jai`, reader limit 1024 including the command). Should: accept the protocol limit, or say the line is too long.

## Terminal, text input and UI

- **A terminal selection copies other text after new output or scrolling.** Select a word in `terminal_view`, `Term.feed` two more lines, Ctrl+Shift+C: the new line is copied. The copy also keeps the row's trailing spaces. The selection is stored as screen cell indexes; it should be stored as history rows.
- **The terminal view takes no input-method text.** `send_composition(*ui, "日本", commit = true); frame(*ui);` on a focused `terminal_view` leaves `session.pending.count == 0` and `ui.ime_active == false`. On X11 typing outside Latin-1 is dropped with it.
- **Removing a focused editor leaves the input method on.** Show a `text_editor` in a `show`, focus it, hide it: `ui.ime_active` stays true.
- **Closing the command palette does not restore focus.** Focus a `text_editor`, open `command_palette`, press Escape, `send_text(*ui, "x")`: the editor does not get it.
- **The palette's `selected` line is not scrolled into view** when it is past the visible lines (`selected = 20` of 30).
- **Grapheme steps stick in invalid UTF-8.** `set_contents(*edit, "caf\xe9 au lait"); move_caret(*edit, 3); move_by(*edit, .CHARACTER, 1);` leaves the cursor at 3; with `"\xe6b"`, Delete does nothing. Each invalid byte should be its own cluster.
- **Tab inserts too few spaces** after multibyte text or with a forward selection: `set_contents(*edit, "é"); move_caret(*edit, 2); insert_tab(*edit, 4);` adds 2 spaces, not 3. The byte column is used.
- **Down after undo uses the old goal column.** Move down from column 9, edit, undo, move down: the column is the earlier one. Undo and redo do not reset `goal_x`.
- **An invalid hex colour stays in the picker's field** after Enter (type `zz`, Enter).
- **A tooltip stays up after its button is removed** and the pointer leaves.
- **A 0 x 0 window logs a false "zero-size rect" warning** for every focusable widget: `resize(*ui, 0, 0); frame(*ui);`. The warning also stays off for that node afterwards (`layout.jai` `warn_zero_size`).

## Library

- **`rgb_to_hsv(1, 0, 1e-8)` returns hue 360**; the documented range is [0, 360) (`Color_Interpolation/color.jai`).
- **Erased terminal cells keep underline and inverse:** `Term.feed(*grid, "\x1b[4;7m\x1b[2J")`, then `grid.cells[9].attr.underline` is true (`Extensions/Terminal/grid.jai` `clear_row`).
- **A `Treemap` border larger than a small item aborts** with `Treemap borders exceed rectangle` (2 px `border_proc`, sizes 1 and 100000 in 100 x 100). Needs a decision.
- **Another program's clipboard content can abort a program.** Put an image or Latin-1 text on the X11 clipboard (`xclip -t image/png -i file`), then `os_clipboard_get_text()`: assertion failure; GetRect's Ctrl+V does the same. The assert is the documented contract. Needs a decision.
- **SDL mapping lines with half or inverted axes** (`+a2`, `+lefty`, `a1~`) are rejected whole by `Gamepad`; an existing test expects it. Needs a decision.

## Examples

- `game2d --pack assets.zip` and `--save file` resolve against the source folder, not the current one (`game/screens.jai` changes directory to `#filepath`).
- `game2d` does not rescale when its window is resized; the view is cropped. Needs a decision.
- `traceview` timeline painting is quadratic in the frame count (`view.jai` calls `frame_height`, which scans every frame, once per bar): a 32000-frame capture takes seconds per paint.
- `music` drops the first line of a lyrics file with a UTF-8 BOM (`player/lyrics.jai`).
- `seek --glob 'd/**/*.jai'` misses `d/a.jai`; `seek needle d/ d` prints each file twice.
- `imageview` export refuses `.PNG` and `.JPG`; with `--cache-mb 1` some visible thumbnails stay blank.
- `kvdb` refuses `SET64` of a 1 MiB value ("request line is too long").
- `kvdb` cannot open a log over 1 GiB (it now says so; before it treated it as empty). Replay should stream.
- `cd examples/term && jacket test` finds no tests, though `examples/jacket.toml` lists `term`.
- The `chip8` assembler rejects a tab between mnemonic and operand.
- `game2d/smoke_game.sh` fails at the autoplay step without `DISPLAY`.

## Outside this hunt's files

- `X11.init_global_display` (`stdlib/X11/wrappers.jai`) passes a Jai `string` as `XNInputStyle` to the C varargs `XCreateIC`; a probe using that form segfaults and works with `.data`.
- `jaic -link_arg --error-limit=0` passes the argument to `cc` as is, though `docs/reference/tools.md` says `ld.lld` spelling is translated.

## Questions for the owner

1. Editor close with unsaved changes: ask with a prompt, discard on a second close, or save a recovery copy?
2. Editor save over an outside change: prompt, or refuse once and overwrite on the second save?
3. Clipboard data that cannot be read: keep the assert, or return "" and log?
4. Treemap border larger than the item: clamp the border, or keep the assert and document it?
5. Glyph larger than the font atlas (now skipped): skip, grow the atlas, or rasterize smaller and scale?
6. Terminal scrollback when the width changes: truncate or pad, or reflow?
7. Click outside a GetRect text input: deactivate it, or keep it active?
8. Caps Lock has no `Key_Code`: add one, or leave it unreported?
9. SDL half and inverted axes: add fields, skip those entries, or keep rejecting the line?
10. `window_rect` width and height are UI points while its position is system points (now documented): keep, or make all system points?
11. Theme sizes are now limited to 4096 points: is that bound right?
12. A positive `[offset:]` in a music lyrics file delays lines; the usual convention shows them earlier: change, or keep and document?

## Not looked at

Engine and `game3d` source, the editor's UI and language-server files, `term` source, `Extensions/UI` `draw`, `shapes`, `icons`, `gpu`, `empty_state`, `scroll`, `Icon`, evdev gamepads, Windows and macOS paths, anything needing a real GPU, audio device, display scaling or window manager.


---

# Area: jacket

# jacket
Fixed 14 (cloud/hunt/jacket). No confirmed bug left unfixed.
## Not looked at
upgrade and toolchain add (need downloads), dep workspace and dedupe in depth, watch under Ctrl-C, coverage internals, Windows and macOS at run time (the Windows Ctrl-C path is only compiled).
## Questions
- `jacket test --list` is stale when compile-time code reads a file (`#run file_exists("flag")`): record such files (recommended), document it, or leave it?
- `jacket test --changed` that selects no test: exit 0 with a note (recommended) or 2 as today?
- `jacket doc` in a project without `[doc] path`: document the project (recommended) or the standard library as today?
- `dep add --name CON` (a name Windows reserves): refuse (recommended) or keep?
- `[test] paths = ["/"]` walks the whole disk: refuse paths outside the project (recommended) or keep?


---

# Area: language-server

# Language server
## Unfixed
- (serious) Requests stay unanswered for over 30 s while compile threads keep compiling with no new input. Seen after some thousands of requests of a random session; branch tmp/lsp-compile-loop: `cargo build --release -p jai-language-server && python3 lsp-compile-loop/loop.py 1`. A copy of the final files does not loop. Cause not found.
- (serious) main.jai loads a.jai and b.jai; open b.jai, edit it, close it unsaved, reopen it: later edits to b.jai no longer affect main.jai.
- Reverting a #load-ed file that is not open to its last good text keeps the old error: break b.jai on disk, send didChangeWatchedFiles, write the original back, notify. Suspect: disk_change_is_invisible (session/config.rs).
- "Extract into variable" on `200` in `g(200)` with `g :: (v: u8)` gives `value := 200; g(value)`, which does not compile; the same for `.ENUM` and float contexts.
- Renaming `$K` in `sq :: (x: $K) -> K #modify { return K == s64, "no"; }` leaves the K inside #modify.
- Seen, not examined: "Extract into procedure" after `using s;`; "Add missing fields" writing `---` or `.[]`; ifx-to-if with a shadowed name; rename of declarations used only in an inactive #if.
- Windows: reinstalling the toolchain version whose server is running fails (editors/vscode/src/toolchain.ts).
## Not checked
macOS, Windows, VS Code end to end.


---

# Area: lint-web

# Lint and web
Fixed 16 (cloud/hunt/lint-web 829cea33e).
## Unfixed
- Playground: recursion about 1,500 deep crashes the compiler (`deep :: (n: int) -> int { return ifx n then 1 + deep(n - 1) else 0; }`, deep(2000)); native `-interp` reports "interpreter stack overflow" at about 4,000. wasm32 needs a lower limit or calls that do not recurse on the host stack.
- Strict lifetime mode flags `for items free(it);`.
- use_after_free misses `array_free(a); a.data.*`; leaked_allocation misses a leak at an early return.
- manual_array_find misses `for a if it == 3 { s = it; break; }`.
- defer_frees_returned and use_after_free both report one `defer free(p); return p;`.
- `/* jailint: allow(x) */` is ignored without a word.
- Lifetime rules are superlinear on one huge procedure.
- `jacket build --target web` from any examples/ folder writes to the same examples/target/out/web.
## Questions
- Playground `current_time_consensus()` says November 2023 (fixed clock). Real clock (recommended) or fixed?
- Extensions/Web `href="{url}"`: refuse `javascript:` URLs at run time (recommended) or leave to the caller?
## Not looked at
Corpus run; webgpu_host.mjs, host_bridge internals, Extensions/WebGPU; the docs playground page in a built site.


---

# Area: macros

# Unfixed bugs: macros, `#insert` and `Code`

## A struct declared by self-inserting `Code` hangs the compiler

Severity: low (contrived program, but no diagnostic).

```jai
x :: #code { S :: struct { #insert x; }; s: S; };
main :: () { #insert x; }
```

Happens: `jaic -check` never finishes; struct layout recurses.
Should happen: the `#insert is nested more than 256 deep` error.
Cause: the nesting count is kept for inserted items and procedures, not for struct members
laid out later.

## A `..Code` parameter without `$` cannot insert its arguments

Severity: low (a compile error; `$args: ..Code` works).

```jai
m :: (c: ..Code) #expand { #insert c[0]; }
main :: () { m(#code {}); }
```

Happens: `cannot use local c in a compile-time expression`.
Should happen: either the argument is inserted, or the declaration asks for `$c`.

## Design questions

1. A backticked `return` written in a macro that another macro calls returns from the procedure,
   while a backticked `defer` or name reaches only the calling macro. Keep, or make `return`
   reach one level too?

   ```jai
   inner :: () #expand { `return 7; }
   outer :: () -> int #expand { inner(); return 1; }
   f :: () -> int { x := outer(); return x + 1; }   // f returns 7
   ```

2. A `break` or `continue` without a backtick in a macro acts on the caller's loop. Keep, or
   require the backtick?

   ```jai
   m :: () #expand { break; }
   main :: () { for 0..3 { m(); } }
   ```

## Not looked at

Macro hygiene across imported modules and `#scope_file`, lambdas inside macros, `Code` node
modification beyond literals, debug info and stack traces of expanded code, the compiler cache
with macros, wasm targets.
## Question
- A backticked `return` in a nested macro leaves the procedure, but a backticked `defer` or name goes one level out: keep, or one level for `return` too?


---

# Area: network

# Confirmed bugs not fixed

## 1. `TCPOPT_TSTAMP_HDR` has the wrong value (medium)

```jai
#import "Basic";
#import "Socket";

main :: () {
    print("%\n", TCPOPT_TSTAMP_HDR);
}
```

Happens: prints `281474993489930`. Should print `0x0101080A`: the C macro's shifts are in parentheses
and `<<` and `|` bind equally in Jai. The fix belongs in the bindings generator, which wrote the
declaration (`internal/bindings/posix/sockets/declarations`). `TCPOPT.TSTAMP_HDR` in `POSIX` is built
the same way (not run).

## 2. A recursive map schema does not build natively (medium)

`m.proto`: `syntax="proto3"; message M { map<string,M> m=1; repeated M r=2; }`

```jai
Proto :: #import "Extensions/Protobuf";
S :: #import "Extensions/Protobuf/Schema"(PATH = "m.proto");

main :: () {
    _, _ := Proto.from_text(S.M, "");
}
```

Happens: `global 'type_info.Entry_Codec(string, *M, 13, 16)' refers to '__init_Entry_Codec(...)', which
was never lowered`. Should build, as it does under `-interp`. `google.protobuf.Struct` has this shape.
The fault is in the compiler, not the module.

## 3. `connect_unix` on epoll waits out its deadline when the backlog is full (medium)

```jai
#import "Basic";
Io :: #import "Extensions/Io";

main :: () {
    Io.io_run((_: *void) {
        listener, _ := Io.unix_listen("/tmp/backlog.sock", backlog = 0, replace = true);

        for 1..3 {
            Io.with_deadline(2000, #code {
                stream, error := Io.connect_unix("/tmp/backlog.sock");
                print("% %\n", it, error);
            });
        }

        // Accepting now does not wake a connect that is already waiting.
    }, null);
}
```

Run with the epoll engine. Happens: a connect that meets a full backlog waits until its deadline, even
after the listener accepts. Should connect once there is room, or fail at once with a clear error.
Choices: a helper thread, a timed retry, or an immediate error.

## 4. io_uring closes connections it accepted ahead when `io_run` ends (medium)

```jai
#import "Basic";
Io :: #import "Extensions/Io";

listener: Io.Tcp_Listener;

main :: () {
    Io.io_run((_: *void) {
        listener, _ = Io.tcp_listen("127.0.0.1:0");
        address, _ := Io.local_address(listener);
        first, _ := Io.connect(Io.address_to_string(address));
        second, _ := Io.connect(Io.address_to_string(address));
        accepted, _ := Io.accept(listener); // the second is taken from the backlog too
    }, null);

    Io.io_run((_: *void) {
        Io.with_deadline(1000, #code {
            stream, error := Io.accept(listener);
            print("%\n", error);
        });
    }, null);
}
```

Happens: the second connection is closed with the first `io_run`, so the next accept never gets it.
Should still be accepted, as on epoll. Choices: one-shot accept, a queue that stays with the listener,
or document it.

## 5. Blank lines restart the HTTP server's `header_timeout` (low)

```jai
#import "Basic";
#import "Extensions/Http";
Io :: #import "Extensions/Io";

app: App;

main :: () {
    app.config.address = "127.0.0.1:8080";
    app.config.header_timeout = 1000;
    serve(*app);
}
```

Send `G`, wait, or send empty lines every half second before a request line. Happens: each empty line
starts the wait again, so the connection is held past `header_timeout`. Should be answered `408` or
closed one `header_timeout` after the first byte.

## 6. Mail recipients are put into `RCPT TO` unchecked (low)

```jai
#import "Basic";
#import "Mail";

main :: () {
    smtp := Mail_Server.{ host = "127.0.0.1", port = 2525 }; // a local server that logs its commands
    message: Mail_Message;

    message.from = "<a@example.test>";
    message.to = .["<b@example.test> NOTIFY=NEVER"];

    mail_send(smtp, message);
}
```

Happens: the text after `>` reaches the server as an ESMTP parameter of `RCPT TO`. Should be refused, as
a line break is.

# Behavior that needs a decision

- Postgres: `service=` and `requirepeer=` in a connection string are ignored without a word.
- Postgres: `hostaddr` with `sslmode=verify-full` and no `host` checks the certificate against `localhost`.
- Postgres: releasing a pooled connection keeps its session state.
- Postgres: a `COPY` through `query_dynamic` leaves the connection unusable.
- Storage: `.part` files of killed saves stay, and `list` follows links that leave the save folder.
- Http: `body_timeout` and `write_timeout` count each read or write, so a slow trickle holds a connection.
- Http: `Path` and `Rest` parameters are percent-decoded and can hold `..`; serving files needs a check.
- Tls: a server with `client_auth` does not read `crl_pem`.
- Mail: display names outside ASCII in `From` and `To` are not encoded.

# Not looked at

- Curl: only declarations, nothing hand-written to test.
- Data races: no thread sanitizer was available.
- Hostile DNS replies.
- Windows and macOS code paths.
- h2spec was not run.
- HTTP server: TLS, upgrade and multi-thread shutdown paths.
- WebSocket under load.
- Io_Uring bindings.


---

# Area: programs-games

# Unfixed: programs and games hunt

Found while writing eight programs with jacket. Check a program with `jaic -check file.jai`.

## Confirmed bugs

### 1. A call that no overload nearly takes lists no candidates

Severity: low. Decided: list up to three.

```jai
#import "Basic";
f :: (x: s32) {}
f :: (x: s64) {}
main :: () {
    f("a", 2, 3);
}
```

Happens: `no overload of f matches these arguments among 2 overloads`, and nothing else.
Should: also note up to three candidate headers. `crates/jaic/tests/overload_near_misses.rs` covers the current behaviour.

### 2. An `enum_flags` value passed as a `bool` gets no help

Severity: low.

```jai
F :: enum_flags u8 { A; B; }
take :: (on: bool) {}
main :: () {
    f := F.A;
    take(f & .A);
}
```

Happens: `argument of type F does not match parameter type bool`.
Should: suggest `!= 0`, as `if f & .A` already works.

### 3. `^T` for a pointer gets no hint

Severity: low.

```jai
Workers :: struct {}
f :: (w: ^Workers) {}
main :: () {}
```

Happens: ``expected expression, found `^` ``.
Should: say that a pointer type is written `*Workers`.

### 4. An error in a field note of `Extensions/Args` points into the library

Severity: low.

```jai
#import "Basic";
Args :: #import "Extensions/Args";
Options :: struct { depth := 4; @bogus }
HELP :: Args.Help(Options).{ depth = "Depth" };
main :: () {
    o := Args.parse(Options, HELP);
    print("%\n", o.depth);
}
```

Happens: the location is in `Extensions/Args/generate.jai`. The message does name `Options.depth`.
Should: point at the field.

### 5. A redeclared local has the code `proc-already-declared-scope`

Severity: trivial.

```jai
main :: () {
    x := 1;
    x := 2;
}
```

Should: a code that does not say `proc`.

### 6. A texture loaded before the render target is set fails silently

Severity: low. Needs a display; not rechecked at the end of the hunt.

```jai
#import "Basic";
Window_Creation :: #import "Window_Creation";
Simp :: #import "Simp";
main :: () {
    window := Window_Creation.create_window(320, 240, "t");
    texture: Simp.Texture;
    print("%\n", Simp.texture_load_from_file(*texture, "any.png"));
    Simp.set_render_target(window);
}
```

Happens: with a valid `any.png`, prints `false` and logs nothing.
Should: log an error that names `set_render_target`.

### 7. A cached build through `build.jai` keeps old library code

Severity: medium (wrong program). `unit_cache` belonged to another branch; reported to the orchestrator. Not rechecked at the end of the hunt.

Build a program through a `build.jai` workspace with `-cache`, change the body of a library procedure it calls, and build again.

Happens: the program still runs the old body. A direct `jaic main.jai -cache` compile picks up the change.
Should: rebuild the changed library.

### 8. lldb does not find a member reached through `using`

Severity: low. Belongs to the debugger design work.

```jai
Body :: struct { position: float; }
Player :: struct { using body: Body; }
main :: () {
    player: Player;
    player.position = 1;
}
```

Happens: `p player.position` fails at a breakpoint on the last line.
Should: print `1`.

### 9. lldb asks for `->` on a pointer

Severity: trivial. In a procedure with a parameter `list: *Move_List`, `frame variable list.count` answers `Did you mean "list->count"?`. Jai writes `list.count`.

## Proposals

- Console input: no portable way to read a line from standard input, and no page says how. `Extensions/File` `open("/dev/stdin")` with `read_line` works on POSIX only. Choices: (a) a standard-input stream in `Extensions/File`, (b) a small new module, (c) document the POSIX way.
- Raw console input: a terminal program needs POSIX `tcsetattr`; `Extensions/Terminal` is an emulator only.
- `jacket new x`, then `jacket dep add raylib`, fails until `git init`. The message says so. The choice is with the owner.
- `Extensions/UI` and `Simp` have no WebAssembly backend, so a browser build needs a second WebGPU front end.
- No page under `docs/` covers `Simp`, `Window_Creation` or `Input`; the examples are the only way in.
- Examples worth adding: a chess game (compile-time tables, `for_expansion`, threads, `Extensions/Args`, `jacket test`) and a software glTF renderer (`Extensions/Gltf`, `Extensions/Linear`, threads, PNG output without a GPU).

## Not looked at

- Windows, macOS, Android and iOS: every program was run on Linux only, plus one in headless Chromium.
- A real GPU, window manager, audio device or gamepad; sound was checked by writing WAV files.
- `jacket bench`, `jacket doc`, the language server in an editor, fuzzing, networking modules and databases.
- `#asm`, SIMD, the C ABI and bindings generation, which other branches own.


---

# Area: programs-network

# Unfixed: eight programs written with jacket

Severity: **serious** (wrong results or a crash with no explanation), **medium** (a user gets stuck), **minor**.

## Bugs

### 1. A changed standard library is ignored by `jacket build` (serious, being fixed elsewhere)

`stdlib/Extensions/Zz/module.jai`:

```jai
greet :: () -> string { return "one"; }
```

A `jacket new` program:

```jai
#import "Basic";
#import "Extensions/Zz";
main :: () { print("%\n", greet()); }
```

Run `jacket build`, change `"one"` to `"two"`, run `jacket build` again. The program still prints `one`; it should print `two`. Cache segments are written with an empty file manifest: `UnitCache::flush_code` runs before `flush_disk` sets the library files, and `run.rs` passes only the build program's `library_files()`, not the workspaces'. Deleting `target/cache/units` clears it. Do not fix twice: the compile-time work already has it.

### 2. `Io.lock` in a cancelled fiber takes nothing (medium)

```jai
Io.lock(*mutex);        // in a cancelled fiber: returns .CANCELED, lock not taken
defer Io.unlock(*mutex); // asserts "unlock of a Fiber_Mutex that is not locked"
```

A server handler whose client went away hits this in its cleanup. Ignoring the result of `lock` should at least warn (question 5).

### 3. `expect_equal` rejects an enum literal (medium)

```jai
#import "Extensions/Testing";
State :: enum { WAITING; DONE; }
main :: () { s := State.WAITING; expect_equal(s, .WAITING); }
```

`could not infer polymorphic type $U`. It should compile.

### 4. `File_Watcher` is in no guide (medium)

Nothing in `docs/book` or `docs/extensions` mentions `#import "File_Watcher"`, so someone who wants to watch a folder does not find it. `docs/extensions/file.md` should point to it.

### 5. A temporary result kept too long fails silently (medium)

```jai
F :: #import "Extensions/File";
path := F.join("a", "state.json");   // temporary storage
reset_temporary_storage();
F.write_text(path, "x");             // writes to garbage, or fails with a garbled path
```

`F.join` is documented as temporary; `F.executable_path` is too, and `file.md` does not say so. No lint reports a temporary result that outlives a reset.

### 6. `#insert` arguments on the wrong side (minor)

```jai
#import "Basic";
each :: (body: Code) #expand { for 0..2 { #insert body(break = break); } }
main :: () { each(#code { break; }); }
```

Says ``unknown identifier `break` `` at the caller's code. It should say the form is `#insert (break = ...) body;`.

### 7. Smaller items (minor)

- `F.Stream.write` takes only `[] u8`; `Io.write` and `F.write_text` take a `string` too: `F.write(*stream, "x")` does not compile.
- `Process.create_process` returning false gives no reason.
- `Args.parse(Cli)` without a help literal says `missing argument for baked parameter help`, and a field without help text warns inside `Args/generate.jai`, not at the field.
- `Io.join(x)` suggests only other modules' `join`.
- `File.make_temp_dir`'s result type and `seek`'s `from` argument are not shown in the docs.
- No documented way to read a line from standard input.
- No documented way for one fiber to wake another blocked in a WebSocket `read`.
- `jacket.md` and `cli.md` disagree on the status line when output is a pipe.
- A compile-fail test's expected output records line numbers inside library files (question 1).

## Questions for the owner

1. Compile-fail expected output records line numbers inside library files, so a library edit breaks the test. Mask them, or keep?
2. `Pg.Pool` belongs to one scheduler, while `Http.serve` shares `app.state` across threads. Make the pool usable across threads, add a per-thread state hook to Http, or only document it?
3. `Extensions/Http` and `Extensions/Testing` both export `expect_equal` with the same parameters. Rename one, or keep? (Bug 3 is the same procedure: add an overload, change its signature, or keep?)
4. Http has no cookie helpers and no client cookie jar. Add them, or not?
5. Should `Io.lock` be `@UseResult`, or stay?
6. `-interp` on a build file that makes several executables runs the first. Keep, fail, or choose by name?
7. A named `#import` repeated in two `#load`ed files is an error. Keep, or allow when both name the same module?
8. Add a public enum-from-name helper (Postgres and Protobuf hold private copies), or not?
9. Should `Testing.expect` and `require` take format arguments like `assert`, or stay?
10. Should `Io` get UDP (servers poll `udp_receive` with `sleep(1)`), or stay TCP only?

The `#scope_module` use warning was also asked and is settled: a warning.

## Not looked at

Windows and macOS; WebAssembly; `jacket bench`; the language server; the debugger on the file synchroniser; recovery of the synchroniser after its server is killed mid-write.


---

# Area: programs-tools

# Unfixed bugs from the tools-and-languages programs

## `??` is reported as a syntax error with no hint (minor)

```jai
#import "Basic";

main :: () {
    a: *int;
    b := 1;
    c := a ?? *b;
    print("%\n", c.*);
}
```

Happens: `error[parse-expected-token]: expected `;` after statement, found `?``, with the help `end the statement here with `;``. As a call argument it says `expected `)` in argument list, found `?``.

Should: say that there is no `??` operator and show `ifx a then a else b`. The `;` help leads a user the wrong way.

## Not looked at

- Programs 3 to 10 were not written: version control tool, terminal spreadsheet, site builder, log analyser, build metaprogram, plugin host, ray tracer or simulation, library package with a second project.
- Program 1 (a small compiler that writes WebAssembly, with tests and a benchmark) works. Program 2 (a Lisp bytecode VM with a garbage collector) runs, but has no tests or benchmark yet.
- Windows and macOS.


---

# Area: sema

# Meaning checks (sema)
Fixed 12 (cloud/hunt/sema dca928c0a).
## Unfixed
- `#module_parameters (E := Kind.X)` accepts `E=3` and `E="zz"`; E takes that type. Needs a check after the header, since Kind is declared later.
- `#bake_arguments f(x = 5)` on `f :: (x: $T, k: int) #modify {...}` says "#modify needs polymorph variables"; accepting it as is would skip the modify.
- Compile time grows about 3x per nesting level of quick lambdas, `m(1, a0 => m(a0, a1 => m(a1, ...)))` (12 deep 0.2 s, 16 deep 12 s, debug build), and of `t(t(t(x)))` with `t :: (c: Code) -> c.type #expand`.
- `f :: (g: (x: $T) -> T, y: T)` with an untyped lambda says "unknown identifier T", not "could not infer T".
- After `#if true { #scope_file }`, unused_private_declaration calls `b := 2;` private and offers to delete it, though other files see it. (assigned: compiler bugs)
- A `main` under #scope_file gives "has no main procedure"; `-interp` exits 0 without a word.
## Questions
- `C :: 0xFFFF_FFFF_FFFF_FFFF` prints -1 but `C > 0` is true and `C / 2` unsigned: u64 (recommended) or signed everywhere?
- `break`/`continue` in a macro's own body act on the caller's loop: keep (recommended) or error?
- `return` in Code the caller wrote leaves only the innermost macro that inserts it: keep (recommended)?
- `using SomeModule;` in a struct does nothing, and `using,only(missing_name) M :: #import "X"` is accepted: error (recommended, after a corpus check) or make them work?
## Not looked at
#asm, SIMD, C ABI, interpreter, direct, consteval, type tables, unit cache; code export and build options only lightly.


---

# Area: stdlib-core

# Unfixed bugs

Confirmed bugs in the base of the standard library that are not fixed on this branch.

## Standard library

### `Stack_Allocator` stays occupied after every block is freed (low)

```jai
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    storage: [4096] u8;
    s: Stack_Allocator;
    init_in_memory(*s, storage.data, storage.count);
    a := allocate(*s, 100);
    b := allocate(*s, 100);
    m := mark(*s);
    c := allocate(*s, 100);
    free(*s, b);   // out of order: deferred
    rewind(*s, m); // b is now the newest, and already released
    free(*s, a);
    st := statistics(*s);
    print("used % blocks %\n", st.used, st.blocks);
}
```

Prints `used 260 blocks 2`; should print `used 0 blocks 0`. `rewind` should pop released blocks it exposes.

### A too-small `init_in_memory` leaves a pool initialized (low)

```jai
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    small: [4] u8;
    big: [4096] u8;
    pool: Object_Pool(s64); // `Handle_Pool(s64)` does the same
    print("small: %\n", init_in_memory(*pool, small.data, small.count));
    print("big:   %\n", init_in_memory(*pool, big.data, big.count));
}
```

Prints `small: 0`, then asserts `already initialized`. The documented result 0 should leave the pool usable.

### Handles and ranges of another allocator are accepted (medium)

```jai
#import "Basic";
#import "Extensions/Allocators";

main :: () {
    p, q: Handle_Pool(s32);
    init(*p, 4);
    init(*q, 4);
    hp, _ := add(*p, 111);
    add(*q, 222);
    item := get(*q, hp);
    print("get = %\n", ifx item then item.* else -1);
    print("release = %\n", release(*q, hp));

    x, y: Offset_Allocator;
    init(*x, 1000);
    init(*y, 1000);
    rx, _ := allocate(*x, 100);
    ry, _ := allocate(*y, 100);
    print("free(y, range from x) = %\n", free(*y, rx));

    h: Offset_Allocator;
    init(*h, 4096);
    r1, _ := allocate(*h, 1010);
    s1, _ := allocate(*h, 16);
    r2, _ := allocate(*h, 992);
    s2, _ := allocate(*h, 16);
    rest, _ := allocate(*h, 4096 - 1010 - 992 - 32);
    free(*h, r1);
    free(*h, r2);
    st := statistics(*h);
    _, ok := allocate(*h, st.largest_free);
    print("largest_free = %, fits = %\n", st.largest_free, ok);
}
```

Prints `get = 222`, `release = true`, `free(y, range from x) = true` and `largest_free = 1010, fits = false`. The doc comments
promise null, false, false and a request that fits. Either the code checks an allocator id, or the docs drop the promises.

### `Memory`'s `with_unwraps` adds nothing (low)

```jai
#import "Basic";
M :: #import "Memory"(with_unwraps = true);

main :: () {
    a, b: [128] u8;
    M.copy_128(b.data, a.data);
}
```

Fails with `module Memory has no exported member copy_128`, which the module's docs name.

### The Unmapping allocator never returns memory (medium, debugging only)

```jai
#import "Basic";
#import "Unmapping_Allocator";

main :: () {
    a := get_unmapping_allocator();
    for 1..100000 {
        p := cast(*u8) a.proc(.ALLOCATE, 4096, 0, null, a.data);
        if !p {
            print("allocation % failed\n", it);
            break;
        }
        memset(p, 1, 4096);
        a.proc(.FREE, 0, 4096, p, a.data);
    }
    deinit_unmapping_allocator(a);
}
```

On Linux, fails near allocation 32755 with everything before it freed: freed pages are only made read-only, stay resident and
each use a mapping. `deinit` releases none. It should run to the end. The docs on this branch describe what it does today.

### Five `Basic` tests fail with `jacket test --release` (low)

`jacket test --release --path stdlib/Basic` fails `checked-narrow-cast` (needs cast checks), `stack-traces`, `leak-graphs`,
`leak-ownership` and `leak-report-scale` (leaks are told apart by stack trace, which a release build records none of). No test
header note names a release build, so each needs either such a note or assertions that hold in both builds.
They are the only release-build failures among the modules this branch changes.

### `Check` misses a fixed array reached through `using` (low)

```jai
S :: struct { arr: [4] u8; }

main :: () {
    s: S;
    using s;
    p: *u8;
    p = arr;
}
```

With `+Check` nothing is reported; the same assignment of `s.arr` is. The compiler exports no declared type or cast node here.

## Compiler (sent to the sessions that own these areas)

### Arguments of a `..Code` parameter are run (high)

```jai
#import "Basic";
a :: () -> int { print("a runs\n"); return 1; }
b :: () -> int { print("b runs\n"); return 2; }
c :: () -> int { print("c runs\n"); return 3; }
w :: ($args: ..Code) #expand {}

main :: () { w(a(), b(), c()); }
```

Prints `b runs` and `c runs`; should print nothing. So `print_vars(next(), next(), next())` calls `next` five times.

### Exported code loses a parameter's `$` (medium)

```jai
#import "Basic";
C :: #import "Compiler";

rebuild :: (code: Code) -> Code {
    root := C.compiler_get_nodes(code);
    return C.compiler_get_code(root);
}

#insert #run rebuild(#code { mk :: ($n: int) -> [] u8 { x: [n] u8; return x; } });

main :: () { print("%\n", mk(3).count); }
```

Fails with `array size must be a non-negative constant`; should print `3`. `crates/jaic/src/sema/code_export/procs.rs` adds a
second `flags` field after the one from `decls.rs`, and the first wins.

### `: =` is rejected in a return list (low)

```jai
f :: () -> (y: = "s") { return; }
main :: () { f(); }
```

Fails with `expected expression, found =`; `: =` is accepted in other declarations.

## Questions for the owner

1. `calendar_to_apollo` returns zero for 1969-12-31 23:59:59 UTC, as two tests expect. Keep, or return that time?
2. `to_s128(cast(u64) 0xffff_ffff_ffff_ffff)` is -1, as a test expects. Keep sign extension, or keep the value?
3. A leak report counts memory that both a leak and global data reach as the leak's child, and counts global-held memory
   as marked. Keep (now documented), or count reachable memory as neither?
4. Should a `Thread_Group` worker's temporary storage be reset after each item, or must the procedure do it (documented)?
5. Should `thread_deinit` release a thread that was never started, or keep asserting?
6. Should each thread get its own random stream, or keep copying the context's state (documented)?
7. Should `atomic_add` on a pointer count bytes, or elements?
8. Should `wait_until_idle` be public in `Thread`, or stay internal?
9. `random_get_within_range` with infinite bounds: keep `Inf`/`NaN`, assert, or return a defined value?
10. `Deep_Copy` rejects fixed array members: keep, or copy them?
11. References of different sizes to one address get separate copies in `Deep_Copy`: keep, or add a pass that shares them?
12. A NaN key is added again by every `table_set`: keep `==`, or treat NaN keys as equal?
13. Should a second `remove` in one `Table` or `Hash_Map` loop body assert, as in `Bucket_Array`, or stay unchecked?
14. Should `Relative_Pointers` gain a setter, or stay read-only?
15. `set_value_from_string` reads `"a\"b"` as `a\`: read escapes, or document the raw form?
16. The Program_Print plugin names output by file name only: keep, or add the folder?
17. `print_vars` shows `1.5` as `0.00000015e7`: a shorter form, or keep the precise one?

## Not looked at

- Windows, macOS, wasm and freestanding paths; no program here ran on them.
- `Process/windows-native.jai`, `System/windows.jai`, `Basic`'s Windows calendar, clock and file files.
- The memory visualizer with a viewer attached, most of `internal/rpmalloc-engine`, the Iprof overlay and history views,
  the Debug dialogs, `Check`'s binding verification.
- Allocators that fail or return other alignments, beyond `Xar` and temporary storage.
- On Linux, `get_number_of_processors` ignores its kind argument (read, not shown: no machine with SMT).
- Release-build tests of modules other than `Basic`.


---

# Area: syntax

# Unfixed: syntax hunt

Programs are run with `jaic file.jai -check` unless a line says otherwise.

## Confirmed bugs

### 1. `ifx` over multi-value calls gives every name the first value (serious: wrong results)

```jai
#import "Basic";
a :: () -> string, int { return "A", 1; }
b :: () -> string, int { return "B", 2; }
main :: () { c := false; s, n := ifx c then b() else a(); print("% % %\n", s, n, type_of(n)); }
```

Happens: `jaic file.jai -interp` prints `A A string`. A name count that does not match is accepted too.
Should: give both values, or be a compile error (a language choice). Compiler (sema).

### 2. `jailint` panics on a path that is not UTF-8 (low)

`jailint "$(printf 'a\377.jai')"` panics in `std::env::args`. It should report the path as an error or lint it.

### 3. A statement that does nothing is accepted: `inline 5` (low)

```jai
main :: () { inline 5; }
```

Happens: no diagnostic. Should: say `inline` needs a call.

### 4. A lone `@` is accepted as an empty note (low)

```jai
main :: () { x := 1; @
    _ := x; }
```

Happens: no diagnostic. Should: say the note has no name.

### 5. A keyword in expression position is an "unknown identifier" (low)

```jai
main :: () { x := return; }
```

Happens: ``unknown identifier `return` ``. Should: say `return` is a keyword.

### 6. Carets drift after wide characters (low)

```jai
main :: () { s := "日本"; y := nope; }
```

Happens: in a terminal the caret under `nope` sits two columns left, because each character counts as one column.
Should: count wide characters as two. Needs a width table.

### 7. `-exe=` with no value reaches the linker (low)

`jaic file.jai -exe=` ends with `cc: fatal error: output filename may not be empty`. It should be a usage error naming `-exe`.

## Design questions

1. A multi-line ordinary string in a CRLF file keeps the `\r` (`"a<CR><LF>b".count` is 4); a here string does not.
   Choices: normalize to `\n` as here strings do, or keep the bytes as written.
2. `Jai_Lexer`'s header names `token_ahead`, which is private.
   Choices: export it (new public API), or drop it from the header.
3. Bug 1: should `ifx` pass on several values, or be an error?

## Noticed in reading, not confirmed with a program

- `argdef`: `--` and `-` are not handled unless declared; a spelling repeated across `flatten` is accepted; help can print two
  `Options:` headings; `parse=` on a `bool` or a second positional is ignored; block doc comments keep `*` in help.
- The strict and editor parsers word an unclosed block differently (`to close the block`, `to end the block`).

## Not looked at

- The token-stream comparison of `jaifmt` over the corpus in the sandbox (only `stdlib` and `examples` were checked).
- Most of the parser's directive, procedure, aggregate and editor-recovery code, and most of the `Jai_Format` sources.
- `highlight`, `doc_comments`, `docs`, `citations`, `lints`, `module_files` and `paths` in `jaic-syntax`.
