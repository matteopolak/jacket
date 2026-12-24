# Library triage

A report, not to be merged. Each library entry of `UNFIXED-BUGS.md` (branch `cloud/review/unfixed-bugs`), checked on Linux against `next` at 971014eea plus the batch 60 commits of `cloud/fix/library-items-59` and `cloud/fix/protobuf-cycles`. Every "fixed" row had its reproduction run a second time. Nothing was found fixed only on `cloud/fix/hunt-reviewed`. Reproduction programs are named in the rows and are not committed.

| area | rows | fixed | answered | still there | cannot tell |
|---|---|---|---|---|---|
| stdlib-core | 33 | 9 | 5 | 13 | 6 |
| formats | 17 | 10 | 7 | 0 | 0 |
| graphics | 47 | 1 | 2 | 44 | 0 |
| programs-games | 7 | 1 | 0 | 6 | 0 |
| total | 104 | 21 | 14 | 63 | 6 |

A question nobody has decided counts as "still there" when the behaviour it asks about still happens. Graphics rows 36, 37, 38 and 44 are the questions of rows 1, 2, 21 and 22. The six "cannot tell" rows are the hunt's "not looked at" notes. A glTF file just under the accessor limit of formats row 3 still loads slowly in a default build.

## stdlib-core

| # | entry (short) | status | evidence (commit or repro file + output) | severity |
|---|---|---|---|---|
| B1 | Stack_Allocator stays occupied after every block is freed | fixed | 597aa9748; e1.jai prints `used 0 blocks 0` | low |
| B2 | Too-small init_in_memory leaves a pool initialized | fixed | 597aa9748; e2.jai (Object_Pool) `small: 0, big: 503`; e2b.jai (Handle_Pool) `small: 0, big: 204` | low |
| B3 | Handles/ranges of another allocator accepted; largest_free does not fit | fixed | e61c18bb7 (e3.jai now `largest_free = 992, fits = true`) and 2a2f3079c. The other three outputs are unchanged (`get = 222`, `release = true`, `free(y, x range) = true`): the docs dropped the promise, which the entry offered as a fix | medium |
| B4 | Memory with_unwraps adds nothing | fixed | 09a6f7ac6 (docs only). e4.jai still says no member `copy_128`, but the parameter comment now says it adds nothing | low |
| B5 | Unmapping allocator never returns memory | still there | e5.jai: `Cannot allocate memory`, `allocation 32755 failed`. ceb8bad5b only documents that freed pages stay mapped | medium |
| B6 | Five Basic tests fail with --release | fixed | eec17f6bb; `jacket test --release --path stdlib/Basic`: 381 passed, 4 skipped, 0 failed | low |
| B7 | Check misses a fixed array reached through `using` | still there | e7.jai with `-check +Check`: rc=0, no report; control e7b.jai (`p = s.arr`) errors `fixed array used as a pointer` | low |
| C1 | Arguments of a `..Code` parameter are run | fixed | e0712253e; c1.jai prints only `end` | serious |
| C2 | Exported code loses a parameter's `$` | fixed | 122521620; c2.jai prints `3` | medium |
| C3 | `: =` rejected in a return list | still there | c3.jai: `error[parse-expected-token]: expected expression, found =` | low |
| Q1 | calendar_to_apollo returns zero for 1969-12-31 23:59:59 UTC | fixed | 32c64496f; q1.jai: round trip gives unix=-1 | low |
| Q2 | to_s128(max u64) is -1 | fixed | 878ecc3b6; q2.jai: `low=18446744073709551615 high=0` | medium |
| Q3 | Leak report: memory reached by a leak and by global data counts as the leak's child | answered | Documented at `scan_leaks_to_combine` in stdlib/Basic/leak-types.jai (230a27573 covers non-leak marking); q3b.jai still `count=1 children=1`. No owner ruling recorded | low |
| Q4 | Should a Thread_Group worker's temporary storage be reset per item? | still there | q4.jai: `occupied=0, 1000, 2000`. The entry says this is documented, but I found no such note in Thread or internal/thread | medium |
| Q5 | thread_deinit on a never-started thread | still there | q5.jai: aborts, `thread_deinit needs a thread that has finished`. Only a code comment mentions never-started; public doc does not | low |
| Q6 | Threads copy the context's random state | answered | stdlib/Random/module.jai header: each context copy has its own stream, starting from the copied state; q6.jai: both threads draw the same number. No owner ruling recorded | low |
| Q7 | atomic_add on a pointer counts bytes | answered | 8659daa63 documents bytes; q7.jai: `moved 1 bytes` | low |
| Q8 | Should wait_until_idle be public in Thread? | still there | q8.jai (`#import "Thread"`): `unknown identifier wait_until_idle`; only reachable through internal/thread/group-wait | low |
| Q9 | random_get_within_range with infinite bounds | still there | q9.jai: `Inf -NaN -NaN`; docs cover finite bounds only | low |
| Q10 | Deep_Copy rejects fixed array members | still there | q10.jai: assert `Deep_Copy does not support fixed arrays` (deep-copy.jai:175); not mentioned in the docs | medium |
| Q11 | References of different sizes to one address get separate copies | answered | Documented on Deep_Copy (ae8102257); q11.jai: `shared=false` | low |
| Q12 | NaN key is added again by every table_set | answered | Table docs: keys compared with `==`, pass a compare function for other types (NaN not named); q12.jai: `count=2`. No owner ruling recorded | low |
| Q13 | Second `remove` in one Table / Hash_Map loop body is unchecked | still there | q13.jai: after `remove it; remove it;` both have `count=1` while 2 entries remain: the count is silently wrong, no assert | medium |
| Q14 | Should Relative_Pointers gain a setter? | still there | q14.jai: `unknown identifier encode`; the module has only `decode` | low |
| Q15 | set_value_from_string reads "a\"b" as a\ | still there | q15.jai: `true [a\]`; neither escapes nor raw form documented | medium |
| Q16 | Program_Print names output by file name only | still there | q16/main.jai loading a/same.jai and b/same.jai with +Program_Print: one pp_same.txt, holding only `from_b` (a's output silently overwritten) | low |
| Q17 | print_vars shows 1.5 as 0.00000015e7 | still there | q17c.jai: `print_vars(1.5)` prints `0.00000015e7 = 1.5 (float32)` (the label, i.e. a literal argument; variables and values print 1.5) | low |
| N1 | Not looked at: Windows, macOS, wasm, freestanding paths | cannot tell | Only Linux here | low |
| N2 | Not looked at: Process/windows-native, System/windows, Basic Windows calendar/clock/file | cannot tell | Needs Windows | low |
| N3 | Not looked at: memory visualizer with viewer, rpmalloc-engine, Iprof overlay/history, Debug dialogs, Check binding verification | cannot tell | No reproduction given; needs a fresh review | low |
| N4 | Not looked at: allocators that fail or return other alignments (beyond Xar and temporary storage) | cannot tell | No reproduction given; needs a fresh review | low |
| N5 | Linux get_number_of_processors ignores its kind argument | cannot tell | Read only; this machine has no SMT (1 thread per core) | low |
| N6 | Not looked at: release-build tests of modules other than Basic | cannot tell | Not run; no bug claimed | low |

## formats

| # | entry (short) | status | evidence | severity (serious/medium/low) |
|---|---|---|---|---|
| 1 | Printing a struct that holds a view of itself crashes | fixed | 5d9b7cabf. e1.jai exits 0, prints nested `{[...]}` ending in `...`; test print-reaches-itself passes | medium |
| 2 | `to_json` on a cyclic pointer structure crashes | fixed | 5d9b7cabf. e2.jai exits 0, logs "a value of type Node reaches itself; null is written where it does" (writes null, not an error return); test reaches-itself passes | medium |
| 3 | glTF load time grows with accessors sharing bytes | fixed | 5d1f1faa8. e3.jai returns LIMIT in 0.09 s. Residual: the bound is 512 Mi values, so 500 accessors (e3b.jai, under it) still load NONE in 37 s in a default build, about 10 s with `-o` | serious |
| 4 | Typed TOML decoding applies `max_depth` loosely to ignored keys | fixed | 0fd6e5562. e4.jai prints `LIMIT LIMIT` | low |
| 5 | Archive cannot read back its own very compressible output | fixed | 59ca41709. e5.jai (4 MiB) and e5b.jai (64 MiB zeros): ZIP NONE, TAR_GZIP NONE | medium |
| 6 | Subtitles cannot be freed by a program | answered | ff1447dc3: docs now say load with a pool and release it (e6b.jai loads that way; test `releasing_the_pool_frees_a_script` passes). `release_subtitles` stays private by choice, so e6.jai still warns `module-private-name` | low |
| 7a | `get_wav_header` refuses WAVE_FORMAT_EXTENSIBLE | fixed | 3b7984c0e. e7a.jai ok; e7a2.jai reads a real `ffmpeg -c:a pcm_s24le` file (ok, format 1, 24 bit) | low |
| 7b | `gltf_load` refuses KHR_mesh_quantization | fixed | 2e3da253e. e7b.jai quantized mesh loads NONE (hand-built; the MeshoptCubeTest sample itself not run) | low |
| 7c | `gltf_load` refuses a meshopt fallback buffer with no `uri` | answered | Still refused, deliberately: fece9883c makes the RESOLVE error say EXT_meshopt_compression is not decoded (e7b.jai) | low |
| 7d | ZIP ignores `Archive_Item.mtime` | fixed | 17305dde2. e7c.jai reads back `mtime = 1700000000`; test times passes | low |
| 7e | `parse_arguments` refuses `-5` as a positional | fixed | 36f16599d. e7d.jai prints `true ["-5"]`; test negative-numbers passes | low |
| 7f | `calendar_to_apollo` returns zero for 1969-12-31 23:59:59 UTC | fixed | 32c64496f. e7e.jai round-trips to 31 December 1969 23:59:59 (Linux only) | low |
| Q1 | Printing a self-containing value: depth, visited set, or document? | answered | 5d9b7cabf: depth limit, `...` after 32 follows (Basic/format.jai) | medium |
| Q2 | `to_json` on cycles: error or document? | answered | 5d9b7cabf: neither; the writer detects the repeat, writes null and logs an error | medium |
| Q3 | glTF: new cap, dedupe identical accessors, or leave? | answered | 5d1f1faa8: all accessor values together count against the existing `max_buffer_bytes` | serious |
| Q4 | Archive ratio limit: raise, threshold, or document? | answered | 59ca41709: default `max_ratio` is now 1032 (module.jai, docs/extensions/archive.md) | medium |
| Q5 | Subtitles: export a release procedure or correct the comment? | answered | ff1447dc3: comment corrected, no new export | low |

## graphics

| # | entry (short) | status | evidence | severity |
|---|---|---|---|---|
| 1 | Editor discards unsaved changes on window close | still there | drv/editor.py (close), real editor under xvfb: typed zzz, WM_DELETE_WINDOW, exit 0, file still "original" | serious |
| 2 | Editor overwrites file changed on disk | still there | drv/editor.py (save): "outside change" replaced by "original\nzzz" on Ctrl+S | serious |
| 3 | Read-only editor changed by Ctrl+Z / Ctrl+Y | still there | readonly_undo.jai: Z empties the text, Y brings it back | serious |
| 4 | Copy after terminal shrank during drag aborts | still there | term_shrink.jai: session.jai:226 bounds check, index 92 of 92 | serious |
| 5 | `seek` hangs on a FIFO | still there | seek needle d with d/fifo (dir sk): timeout 10, exit 124 | medium |
| 6 | Chat client quits silently on a long line | still there | drv/chat.py: 900 bytes ok; 1030 and 1100 give exit 0 with no message | medium |
| 7 | Terminal selection copies other text after output; keeps trailing spaces | still there | term_sel.jai: selected "row 1" + spaces, after 2 lines copies "row 3" + spaces | medium |
| 8 | Terminal view takes no input-method text | still there | term_ime.jai: ime_active false, commit leaves pending 0 (plain send_text works). The X11 side effect was not re-tested | medium |
| 9 | Removing a focused editor leaves input method on | still there | ime_left.jai: editor gone, ime_active true | low |
| 10 | Closing command palette does not restore focus | still there | palette_focus.jai: after Escape, typed "x" not in editor | medium |
| 11 | Palette `selected` line not scrolled into view | still there | palette_focus.jai: selected=20, "Command 20" not built, "Command 0" is | low |
| 12 | Grapheme steps stick in invalid UTF-8 | still there | grapheme.jai: cursor stays at 3; delete leaves count 2 -> 2 | medium |
| 13 | Tab inserts too few spaces (multibyte / forward selection) | still there | tab.jai: "é" gets 2 spaces; forward selection gives "a def" | low |
| 14 | Down after undo uses old goal column | still there | goal.jai: after undo cursor at col 1, Down goes to col 9 | low |
| 15 | Invalid hex colour stays in picker field | still there | picker.jai: field still "zz" after Enter | low |
| 16 | Tooltip stays after its button is removed | still there | tooltip.jai: still shown after removal and pointer leaving | low |
| 17 | 0 x 0 window logs false "zero-size rect" warning | still there | zerosize.jai: warning for BUTTON "Play"; warned_zero_size stays true | low |
| 18 | rgb_to_hsv(1, 0, 1e-8) returns hue 360 | still there | hsv.jai (written 1.0e-8): h == 360 | low |
| 19 | Erased terminal cells keep underline/inverse | still there | erase.jai: underline true, inverse true | medium |
| 20 | Treemap border larger than item aborts | still there | treemap.jai: assert "Treemap borders exceed rectangle" (treemap.jai:196) | medium |
| 21 | Foreign clipboard content aborts program | still there | clip.jai under xvfb with xclip: PNG, Latin-1 STRING and Latin-1 UTF8_STRING all assert, exit 134 (GetRect Ctrl+V not run) | serious |
| 22 | SDL mapping lines with half/inverted axes rejected whole | still there | sdl.jai: +a2, +lefty, a1~ lines all return false | low |
| 23 | game2d --pack/--save resolve against source folder | still there | relative --pack: "cannot open the pack"; relative --save wrote examples/game2d/game/play.sav (I removed it) | medium |
| 24 | game2d does not rescale on window resize | still there | drv/g.py, images r400.png (cropped) and r1280.png (unscaled, top left) | low |
| 25 | traceview timeline painting quadratic | still there | gentrace.jai then `bin/traceview --smoke`: 4000 frames 0.11 s, 32000 frames 8.5 s | medium |
| 26 | music drops first lyric line with BOM | still there | bom.jai: 1 line, first "second" | low |
| 27 | seek --glob d/**/*.jai misses d/a.jai; d/ d prints twice | still there | in sk2: glob finds only d/sub/b.jai; "d/ d" prints each file twice (d//a.jai and d/a.jai) | low |
| 28 | imageview refuses .PNG/.JPG export; blank thumbnails at --cache-mb 1 | still there | iv.jai (calls viewer module, not the GUI): .PNG/.JPG false; 4 of 24 visible thumbs blank | low |
| 29 | kvdb refuses SET64 of 1 MiB | still there | drv/kv.py: "ERR the request line is too long" (700000 bytes OK) | medium |
| 30 | kvdb cannot open a log over 1 GiB | still there | bigkv.jai wrote 1080047700 bytes; stats: "cannot open kv/big.log", exit 1 (log deleted afterwards) | serious |
| 31 | `jacket test` in examples/term finds no tests | fixed | efb2bf3d3 removed `term` from the list. In examples/term it now runs the examples suite (754 passed, 43 skipped). term itself still has no unit tests | low |
| 32 | chip8 assembler rejects a tab | still there | asm.jai: "expected mnemonic and operand" | low |
| 33 | smoke_game.sh fails at autoplay without DISPLAY | still there | ran with DISPLAY unset: 28 smoke checks pass, then "could not open a window" | low |
| 34 | X11.init_global_display passes a Jai string to XCreateIC | still there | xim2.jai: string form returns a null XIC, .data works (native and -interp). No segfault seen. wrappers.jai:45 still uses the string form | low |
| 35 | jaic -link_arg passes ld.lld spelling to cc untranslated | still there | `jaic la.jai -link_arg --error-limit=0`: cc "unrecognized command-line option" | low |
| 36 | Q1 editor close with unsaved changes | still there | Undecided for window close (see row 1). Closing a tab already asks for a second close (close_armed, read only) | serious |
| 37 | Q2 editor save over outside change | still there | Undecided; see row 2, silent overwrite | serious |
| 38 | Q3 unreadable clipboard: assert or "" | still there | Undecided; assert still fires (see row 21) | medium |
| 39 | Q4 treemap border larger than item | still there | Undecided; assert fires (see row 20) and the border_proc doc does not mention it | low |
| 40 | Q5 glyph larger than font atlas | answered | Extensions/Font skips it: atlas_add doc in Font/text.jai, b806653d0 and a136cadce (logs once). Simp draws such glyphs (CHANGELOG). Read from code and docs, not run | low |
| 41 | Q6 scrollback when width changes | answered | resize_grid doc (Extensions/Terminal/grid.jai): width change drops the scrollback, no reflow. Read from docs, not run | low |
| 42 | Q7 click outside GetRect text input | still there | Undecided and undocumented; gr.jai: input stays active after a click outside | low |
| 43 | Q8 Caps Lock has no Key_Code | still there | drv/caps.py + caps.jai: Caps Lock produces no event (q does) | low |
| 44 | Q9 SDL half/inverted axes | still there | Undecided; line still rejected (see row 22). The parse doc says these axes are not supported | low |
| 45 | Q10 window_rect mixed units | still there | Undecided; q10.jai: at zoom 2 gives x,y 50,60 and w,h 150,100. Documented as such | low |
| 46 | Q11 theme size limit 4096 | still there | No ruling on the bound; q10.jai: font_size 4097 rejected, documented in theme.jai | low |
| 47 | Q12 positive [offset:] delays lyrics | still there | Undecided; q10.jai: +500 moves 1000 ms to 1500 ms. README says "signed offset" without a direction | low |

## programs-games, library entries

| # | entry (short) | status | evidence | severity (serious/medium/low) |
|---|---|---|---|---|
| 4 | Error in a field note of `Extensions/Args` points into the library | still there | `args.jai`: reported at `<stdlib>/Extensions/Args/generate.jai:60:5`; the message names `Options.depth`, but no location in `args.jai` | low |
| 6 | Texture loaded before the render target is set fails silently | still there | `tex.jai` under xvfb-run: prints `false` with no log; the same load after `set_render_target` prints `true` | low |
| P1 | Proposal: no portable way to read a line from standard input, and no page says how | fixed | 6795b3c99 adds `Extensions/File` `standard_input` (choice a), documented under "Standard input" in `docs/extensions/file.md`. `triage-games/stdin.jai` reads piped and redirected lines, compiled and with `-interp`. Windows and a real keyboard not run for this row | low |
| P2 | Proposal: raw console input needs POSIX `tcsetattr`; `Extensions/Terminal` is an emulator only | still there | `rawkey.jai` driven by `pty_drive.py`: a one-byte `read` of `standard_input` gets nothing for `a` until Enter. A search of stdlib (outside generated bindings) and examples finds no `tcsetattr`, `cfmakeraw` or `SetConsoleMode` wrapper | medium |
| P4 | Proposal: `Extensions/UI` and `Simp` have no WebAssembly backend | still there | `triage-games/ui_wasm.jai` with `-os wasm -check`: `#assert failed: Extensions/UI ... has no WebAssembly backend yet`. `triage-games/simp_wasm.jai`: `GL requires its documented native platform` | low (feature) |
| P5 | Proposal: no page under `docs/` covers `Simp`, `Window_Creation` or `Input` | still there | Listing and search of `docs/` today: no page for any of the three (only passing mentions; `extensions/desktop.md` and `webgpu.md` use them). `stdlib/Simp/module.jai` has a module comment with an example | low |
| P6 | Proposal: add a chess game and a software glTF renderer example | still there | No such folder in `examples/` (`engine` loads glTF, but it is not the proposed software renderer) | low |
