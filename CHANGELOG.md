# Changelog

## [Unreleased]

Adds an iOS target, C library bindings at any version, a language specification and a rebuilt Jacket editor example.

### Added

#### Language and compiler

- A call that no overload nearly takes lists up to three candidates.
- `Code_Block` from `compiler_get_nodes` has `parent` and `owning_statement`.
- `struct #align N` and `union #align N` align the whole type.
- A call's `arguments_sorted` follows the parameters, with defaults and variadic values as `Code_Make_Varargs`.
- `-backend direct` no longer calls straight-line `inline` procedures; their bodies go at the call.
- `Extensions/SIMD` operations compile to vector instructions in unoptimized builds too (LLVM, `direct`).
- `-backend direct` uses AVX2 and wasm `simd128` in `#target_features` procedures that name them.
- `jaic -module_units -cache <dir>` rebuilds an optimized program after an edit by optimizing only the folders the edit changed.
- Compile-time debugging steps by statement, shows columns, and links frames in `#insert` text to their `#insert`.
- Debuggers see what a procedure returns instead of `void`.

#### Targets

- Unoptimized builds use jaic's `direct` backend; what it cannot write goes to LLVM.
- `-os ios` builds for iPhone, iPad and the simulator, and `jacket build --target ios-simulator` or `--target ios` makes an `.app`.
- `Extensions/iOS_App` starts a UIKit app with a Metal layer; on iOS `print` also writes to the unified log.
- `POSIX`, `Thread`, `File` and `Time` compile for iOS.
- `Extensions/UI`, `Extensions/Terminal` and `Extensions/WebGPU` compile for iOS, without windows or surfaces.
- `Extensions/UI` compiles for Android, without `run_app`, native menus and the clipboard; `Android/GLES` has the OpenGL ES 2 entry points.
- `-backend direct` builds for arm64 Android.
- A guide to building games for the Steam Deck, checked in a stand-in for the device.
- Release archives include FreeType and HarfBuzz for WebAssembly builds.
- WebAssembly C libraries can call `ldexp`, `frexp`, `alloca` and `strtoul`, and read `errno`.

#### Standard library

- `Extensions/Io` does UDP: `udp_bind`, `udp_connect`, `send_to`, `receive_from`; receives report `.TRUNCATED`.
- `set_close_handler` lets a program ask before its first window closes.
- `Extensions/Storage` saves a program's settings and save games, natively and in web pages. (#117, @max3a3)
- `Extensions/Http`'s client runs in web pages through `fetch`, with the same calls; a server must allow the page.
- `Extensions/Http` reads and sets cookies with safe defaults, and `Client.cookie_jar` keeps them between requests.
- `Extensions/Http`'s `folder_response` serves one folder's files and refuses every way out of it.
- `Extensions/Http` and `Extensions/Testing` share `expect`, `expect_equal`, `run_tests` and `Test_Case`, so both import.
- `Extensions/Digest` computes CRC-32C with the processor's `crc32` instruction on x86-64 processors that have it.
- `POSIX` has `forkpty`, `openpty` and `login_tty` on macOS and iOS.
- `Extensions/SIMD` has `carryless_multiply` and `aes_decrypt_round`, which use the processor's instruction where it has one.
- `Extensions/UI` has `tree_view`, `tab_strip`, `suggest_list`, `split_view`, `empty_state` and `command_palette`.
- `Extensions/UI` has type sizes, semibold text (`Text_Options.weight`), wrapping labels (`Text_Options.wrap_width`) and file icons.
- `Extensions/UI` bundles nine colour themes, listed by `bundled_themes`, with roles for surfaces, code and terminal colours.
- `Extensions/UI` docks can draw panes as rounded panels (`dock_panels`), hide a lone tab (`dock_hide_header`) and move panes (`dock_move`).
- `Extensions/UI` tabs drag to reorder or move between strips, and `drop_target` marks the edges of a drop.
- `Extensions/UI` text views can share one text with `share_text`, and `caret_popup` hangs a popup from the caret.
- The `Extensions/UI` text editor, lists and `scroll` containers have scrollbars that fade, drag and page.
- `Extensions/UI`: Tab and Shift+Tab move keyboard focus, and `stepped_zoom` and `zoom_after_key` handle the zoom shortcuts.
- `Extensions/UI` programs on macOS have an application menu with About, Hide and Quit.
- `Extensions/Terminal` is a terminal emulator without a window, and `terminal_view` in `Extensions/UI` shows a session.
- `Extensions/Desktop` has `wait_for_events`, `watch_pointer` and `fit_window_size`, the size to open a window at.
- `Extensions/Allocators` has `Object_Pool`, `Handle_Pool`, `Offset_Allocator` and `rpmalloc2_allocator` ([allocators](docs/extensions/allocators.md)).
- `Extensions/WebGPU` has `Frame_Queue` and `webgpu_surface_step` to pace frames while a window resizes or minimises.
- `Extensions/File` has `trash`, which moves a file or folder to the user's trash on macOS and Linux.
- `Extensions/Digest` has `CRC64`, and `Extensions/Build_Profile`'s `Build_Hooks` has an `import` hook.
- The `Http` client and server decode `gzip` and `deflate` transfer codings and refuse the ones they cannot decode.
- `Process` can capture a child's output inside a Windows AppContainer.
- `Extensions/Testing`: `expect` and `require` format their message, and `expect_equal(state, .WAITING)` compiles.
- `Extensions/Text` has `enum_from_name`, the enum member a string names.
- `Extensions/File` has `standard_input`, a stream of what is typed or piped in, Windows consoles included.
- `Http.body_of` gives registered handlers and middleware the whole request body.
- `webgpu_create_surface` works in the browser, where it gives the page's canvas.
- `Extensions/Audio.write_wav` writes 16-bit samples as a WAV file.
- `error_text` in `Extensions/Gltf` describes a `Gltf_Error` in one line.
- `gltf_load` reads files that require `KHR_mesh_quantization`.
- `d3d12` has the shader component mapping and filter macros.
- `Extensions/UI` has `text_offset_at` and `text_range_rect` for text editors.
- `JAI_UI_REPORT` makes a UI program write its clickable and focusable widgets to a file.
- `Extensions/File` reads single key presses, without Enter or echo, with `start_key_input` and `read_key`.

#### Bindings

- `Bindings_Generator` reads C++ headers that restate a C or Objective-C library, as metal-cpp does (`namespace_prefixes`, `objc_message_wrappers`).
- `jacket dep add` adds C and C++ libraries such as SDL3, raylib, FreeType and ImGui at any version ([recipes](docs/tools/recipes.md)).
- Such a library is imported as `Extensions/Bindings/<Name>`.
- `jacket dep add` also adds game libraries: GLFW, miniaudio, ufbx, ENet, zstd, Box2D, SQLite, cgltf, Opus, SPIRV-Reflect, VMA.
- `jacket dep add` also adds Lua, SPIRV-Cross, OpenXR, RenderDoc, Tracy, Box3D, KTX, Basis Universal, stb, sokol, Ogg, Vorbis, raygui, Recast.
- `jacket dep add` also adds SDL3_image, SDL3_ttf and SDL3_mixer.
- The `HarfBuzz` recipe binds `hb-ft.h`, which shapes text with FreeType faces.
- A library build that misses a system header says which package to install.
- Releases ship these libraries already built at their default versions; other versions build on your machine.
- `jacket dep sync --target` builds a library's bindings for another system or CPU.
- `pl_mpeg` binds the MPEG-1 video and MP2 audio decoder.
- `jacket dep sync <file>` works with no project, and `jaic` uses what it builds.
- `jacket dep add` adds Vulkan, OpenGL, WebGPU, X11, SDL2, libcurl, libevdev, DXC, mbedTLS, HarfBuzz, MojoShader, meshoptimizer, mimalloc, xxHash, rpmalloc, lz4.
- `JACKET_RECIPES` names a folder of your own library recipes, added to the shipped ones.
- `Bindings_Generator` binds more macros, interface UUIDs and structs of looked-up functions.

#### Tools and editors

- The guide has a chapter on windows, input and drawing.
- The docs have a Specification section: language rules by topic, with keyword, directive and operator indexes.
- `jacket doc` sites get a working playground with no setup; `--no-playground` leaves it out.
- `jaifmt` puts a list with a trailing comma on one line per item, and joins one without it. (#114, @sstadick)
- jailint's `unportable_run` warns about a `#run` that some machine building the program cannot make.
- `jacket build` and `jacket run` keep the incremental cache in folders without a `jacket.toml`.
- `jacket build` and `jacket dep` print a summary grouped by what was built or resolved.
- Lints that check one statement at a time also run on code before a compile failure.
- `shadowed_it` reports a named range loop that reads `it_index` inside another loop.
- A `[[test.setup]]` entry can `check` its outputs, so stale ones stop `jacket test`.
- `jacket.toml`: `every-run = true` rebuilds a test setup whose outputs describe the machine.

#### Examples

- `examples/mirror` synchronises two folders, locally or over TCP, with a watch mode.
- `examples/inventory` is a gRPC service and client with all four call kinds.
- A software renderer example that draws glTF models into PNG files.
- A chess example: a computer opponent on threads, move generation and tests.
- The Jacket editor has docked panes, tabs, nested splits, a file tree, a command palette, a terminal and colour themes.
- The Jacket editor shows completions, hover text and diagnostics from the language server, and renames symbols with F2.
- The Jacket editor reopens its files, splits and zoom on the next start.
- The engine reads game controllers on Linux, with rumble, and the example games play with one.
- The engine registers a game's asset types in one call; its editor saves timeline clips as `.anim` files.

### Changed

#### Language and compiler

- Two `#load`ed files may both import one module under the same name.
- `using,only` naming something the module does not have is an error.
- A `for` range end without a type takes the other's: `for cast(u16) 3..5` counts in `u16`.
- `Module.name` for a name declared under `#scope_module` now warns (`module-private-name`).
- **Breaking:** mistakes once accepted are now errors, such as `x / 0`, `i = j = 5` and `if x;`.
- **Breaking:** `#code,typed` typechecks its expression where it is written.
- **Breaking:** each `#run` starts with empty temporary storage and the context the outermost `#run` started with.
- **Breaking:** `#code,null` has no `.type`: reading it is an error.
- **Breaking:** a call before a later overload declared in the same body is an error.
- **Breaking:** `#type_info_none` on a variable or a struct member is an error, not ignored.
- **Breaking:** an unknown `#library` flag is an error, not ignored.
- `>>,logical` and `>>=,logical` shift in zeros, whatever the sign of the type.
- A `Code` variable holding `#code,null` is false at run time, as `#if` has it.
- Macro result types can use a `Code` argument's `.type`, as in `-> body.type`.
- **Breaking:** `size_of` and `align_of` take a type: write `size_of(type_of(x))` for a value.
- **Breaking:** `#asm` in a program for another CPU, 32-bit x86 included, is an error.
- **Breaking:** `#asm` runs each written instruction, natively too: SHA without SHA-NI now faults. (#115, @nasstymatt)
- **Breaking:** eighteen `#asm` spellings no processor has, and AVX-512ER, are removed.
- **Breaking:** `meow_hash` builds only for x64. `Extensions/Digest`'s `meow` runs everywhere.
- **Breaking:** `cpuid` in a plain `#run` describes the target's processor, not this machine's.
- `#asm ARM64 { }` holds arm64 instructions, run natively or at compile time, with editor completion.
- `jailint` rule `unportable_asm` reports `#asm` blocks a build for another CPU cannot hold.
- `#asm` takes every x86-64 instruction up to AVX-512, with `!d`, `!u` and `!z` rounding.
- **Breaking:** a name that two `using`s bring in is ambiguous, and `..` spreads only into a variadic parameter.
- **Breaking:** in a cross build a plain `#run` describes the target, and `#run,host` this machine.
- **Breaking:** a `#run,host` that cannot run is an error, and `JAIC_NO_HOST_TWIN` is gone.
- **Breaking:** `-backend tpde` and `Build_Backend.TPDE` are removed; use `-backend direct`.
- Compile-time code for another OS reads files and clocks, takes locks and starts processes.
- A Windows machine cross-building lets a plain `#run` use files, time, memory and environment, not processes.
- `-backend direct` with `-cache` keeps unchanged functions between builds on x86-64 and arm64.
- `-unoptimized_backend direct` has LLVM write the builds `direct` cannot, and `-backend direct` refuses options it ignored.
- Checking, compiling and interpreting programs take fewer instructions and less memory.
- A `#modify` block that only computes runs once for the same types.
- **Breaking:** structs compare with `==` only through `operator ==`.
- **Breaking:** unused local constants and structs are checked, and statements in struct bodies are errors.
- Command-line errors show files relative to the working directory.

#### Standard library

- **Breaking:** the enums of `Curl`, `HarfBuzz`, `MojoShader`, `SDL`, `Vulkan`, `stb_image`, `stb_image_resize`, `stb_vorbis` and `xxHash`, except flags, are `s32` on Windows.
- **Breaking:** the flag enums of `ImGui` are `u32` on Windows.
- **Breaking:** `xxHash` lengths on x86 and ARM are `u32`, the library's `size_t`.
- `Extensions/File`'s `write` also takes a string.
- **Breaking:** `Extensions/Testing`'s `expect` and `require` take `loc` by name, not by position.
- **Breaking:** `Testing.run_tests` runs `.{ name, run }` cases; `jacket test`'s table is now `Registered_Test`.
- `free_package` moved from `Extensions/Assets` to `Extensions/Archive`, and `jacket migrate` imports it.
- **Breaking:** `Extensions/SDL3` and `Extensions/Raylib` are now `Extensions/Bindings/SDL3` and `Extensions/Bindings/Raylib`.
- **Breaking:** `Extensions/Pty` is now `Extensions/Terminal`'s `Child` API: `open_session` is `open_child`, and so on.
- **Breaking:** `RadixSort` is removed. `Extensions/Digest`'s `CRC64` replaces `Crc`.
- **Breaking:** Windows `Socket` declarations follow MinGW-w64: wide strings are `*u16`, not `*s16`.
- **Breaking:** `MojoShader` has no HLSL compiler, assembler or preprocessor: `MOJOSHADER_compile`, `_assemble`, `_preprocess` and `_parseAst` are gone.
- `Metal` is generated from Apple's metal-cpp, on any system, and `jacket dep add metal@27` chooses another version.
- `jacket dep add xxhash@0.8` also changes the version the `xxHash` module gives.
- `jacket dep add gl@<version>` also changes the version the `GL` module gives.
- `jacket dep add curl@<version>` also changes the version the `Curl` module gives.
- **Breaking:** `Curl` on Linux has an opaque `FILE` and no glibc `_IO_` records.
- `jacket dep add` also changes the version of the `freetype`, `harfbuzz`, `imgui`, `lz4`, `meshoptimizer`, `MojoShader`, `pl_mpeg`, `stb_image` and `stb_vorbis` modules.
- `jacket dep add sdl2@<version>` also changes the version the `SDL` module gives; it links the system's SDL2.
- **Breaking:** `SDL` drops five sdl2-compat `SDL_HINT_` constants and the C headers' build settings.
- `jacket dep add vulkan@<version>` also changes the version the `Vulkan` module gives.
- `jacket dep add x11@<version>` also changes the version the `X11` module gives.
- **Breaking:** on ARM, `X11`'s wide character pointers are `*s32`, as on x64.
- **Breaking:** `GL_Procedures` of `GL` no longer has `gl_version_major` or `gl_version_minor`.
- **Breaking:** `khronos_boolean_enum_t` of `GL` is signed on Windows.
- **Breaking:** `GLhandleARB` of `GL` is a `u32` on Linux and Windows, as in the OpenGL headers.
- **Breaking:** `CAMetalLayer`'s `presentsWithTransaction`, `EDRMetadata`, `developerHUDProperties` and `preferredDevice` are procedures of `Metal` that take the layer.
- `Bindings_Generator` leaves out the comments of Apple SDK headers unless `keep_apple_sdk_comments` is set.
- Byte-set and regex searches on x86-64 use SSE4.2 or AVX2 when the processor has them.
- `Extensions/Fuzz` releases what each case allocated and did not free.
- `thread_deinit` releases a thread that was never started instead of asserting.
- SDL mapping lines with half or inverted axes are read, without those entries.
- **Breaking:** `d3d12` methods that return a struct now return it by value, without `__ret`.
- **Breaking:** `Extensions/UI` highlight procedures also take `line_start` and `data`.

#### Tools and editors

- `LICENSE-EXCEPTION` now covers sites made with `jacket doc` and the page and scripts of web builds: any license works.
- Generating bindings uses the machine's libclang, which releases no longer ship, and says how to install it.
- The language server rechecks less after edits, and not at all for blank lines or comments.
- Tools built from a checkout find its `stdlib/` without `JAIC_STDLIB`.
- `jacket migrate` rewrites imports of moved modules and their renamed names.
- `jailint` warns when the result of `Io.lock` is ignored.
- `jacket new` and `init` start a git repository outside one; `--no-git` leaves it out.
- `jacket doc` in a project documents it; `--stdlib` documents the standard library.
- `-codegen_units 0` chooses the number of modules automatically, like `-j 0`.
- `jaic -deps` and `-deps_file` also list the files that compile-time code opens for reading.
- `jacket run` lists a build's several programs instead of running the last; `--bin` picks one.
- Compile-fail expected output drops library line numbers; `jacket test --accept` updates old ones.
- **Breaking:** `jacket doc` fails on a failing `console` command unless its block says `fails`/`warns`.

### Fixed

#### Language and compiler

- `jaifmt` formats a range whose end starts with a point, such as `1.. .5`.
- A polymorphic procedure can again be passed to a `$f` procedure parameter.
- A typed integer constant compared with a float literal no longer rounds to `float32`.
- Array literals with a `#run` value no longer reject numbers that fit in another order.
- A `#run` result pointing one past a global array now keeps that address.
- Compile-time `memcpy` and `memcmp` now check every byte they read, not the first.
- `#run` results of distinct string types now keep their text in the executable.
- `a[f()], x = 1, 2` no longer runs `f` twice.
- An `ifx` without `then` no longer evaluates its value twice.
- `n + pointer` no longer evaluates its operands twice.
- A sign-bit flag reads negative, and named decimal constants no longer wrap.
- `0xFFFF_FFFF_FFFF_FFFF > 0` is false: constant folding reads high-bit `s64` constants as negative.
- Padding in a struct that `#run` returns is zero, so building the same program again gives the same bytes.
- Printing deeply nested values on a fiber no longer overflows the interpreter's stack.
- Code, `#modify` blocks and member defaults that need themselves are errors, not hangs or crashes.
- A note about a declaration underlines its name, not the whole header.
- `inline 5;` is an error: `inline` needs a call or a procedure.
- A lone `@` is an error, not an empty note.
- `jacket run -interp` loads only the library an absolute `#library` path names.
- A string literal spanning lines in a CRLF file holds `\n`, not `\r\n`.
- `a, b := ifx c then f() else g();` gives each name its own value, not the first one twice.
- `jaifmt --stdin` says why it refuses input, and accepts empty input.
- A `main` private to its file is an error under `jaic -interp` too, and the error says so.
- Nested quick lambdas and macro calls no longer double compile time with each level.
- A float module parameter given an integer stays a float.
- Error carets line up after wide characters.
- A lambda that writes its parameter types binds `$T` from them.
- A named return value can be declared with `: =`.
- Simp logs why a texture loaded before a render target fails.
- `jailint` no longer offers to delete a declaration after an `#if` that holds `#scope_file`.
- `#bake_arguments` that fixes every polymorph variable runs the `#modify` block on the values.
- VS Code stops tests started from a lens, opens generated code and survives builds that print a lot.
- In `#insert` replacements, `return` leaves the macro, and backticks and `remove` work.
- Members below their type's alignment (`#align`, `#no_padding`) no longer fault on strict-alignment targets.
- `unused_import` no longer removes an import that adds a context member or runs code.
- `jailint --fix` no longer breaks code, changes what it does or drops comments.
- Editor rename, extract and inline are refused where they would change what code does.
- An invalid memory access in compile-time code is reported at its line, with the calls around it.
- A build program run with `-cache` uses an edited standard library file, not the version it kept.
- Arguments after the first of a `..Code` parameter are no longer run.
- Debuggers show the members of anonymous structs and unions, and of `using Type;`.
- The language server no longer stops answering after an edit that leaves a file's text unchanged.
- Now errors: string escapes above 255, misspelled cast modifiers, `using` on a number, duplicate `case;`, misplaced `#through`.
- Also errors: parameters baked twice, `for_expansion` without `#expand`, `return` in deferred code, enum members past their type's maximum.
- Returning named struct results in another order, or past a `defer`, gives the values written.
- A module parameter defaulted to an enum member has that enum's type.
- `return 1, b = 2;` works when the first result has no name.
- A `return` that writes one result twice is an error.
- A named `return` that leaves out an unnamed result is a compile error, not a run-time trap.
- Compile-time code that uses SIMD byte lookups or 128-bit integers runs faster on Windows.
- Compile-time code calls C procedures faster when C may call it back.
- A macro's `return` that leaves out a result is an error, instead of returning garbage.
- A macro's named results can be assigned in its body, as a procedure's can.
- `Type_Info_Struct.members` lists the constants a struct declares inside `#if` branches.
- With `-cache`, a `#modify` block that reads type information no longer rejects types it accepts.
- Opening a file no longer runs unused macros' or polymorphs' compile-time code, programs or services.
- A macro with results that reaches its end without `return` warns and stops, not returns garbage.
- A wasm build fails, naming the library, instead of writing a module that cannot load.
- On Windows, `jaifmt` no longer needs the Visual C++ redistributable.
- macOS programs and compile-time code open system frameworks by their relative paths. (#116, @diimdeep)
- A build script that exits after a failed program no longer hides that program's errors in the editor.
- Errors and fix previews cut a very long source line down to the part around the mistake.
- `ALL :: ~0` takes the type it meets: a signed or narrower unsigned parameter, variable or comparison.
- Importing a module for another system reports its `#assert`, not a library compile-time `malloc` could not load.
- A `#run` integer and a literal take the same type in either order, in operators, arrays and `$T`.
- On Windows, environment variables set while the program runs are read back.
- Inserting a call node flagged `RETURNS_PROCEDURE_POINTER_ONLY` gives the procedure instead of calling it.
- `#run` code on a fiber, so inside `io_run`, can call procedures the compiler has not built yet.
- A name an `#insert` declares is no longer reported unknown when another module needs it during that expansion.
- A procedure value converts to `*void` without a cast, so a looked-up `GetProcAddress` result can be returned as one.
- A procedure with a wrong signature, passed to a polymorphic one, reports that error instead of becoming `*void`.
- A second build with `-cache` no longer fails with `invalid Code scope` when compile-time code calls `add_build_string`.
- A module in a Windows folder is imported by its path without a `\U` escape error.
- With `-cache`, a build from a warm cache writes the same bytes as the first one.
- With `-cache`, build programs get the same messages from a warm cache as from the first build.
- Deep recursion in the playground works, and endless recursion is reported instead of crashing the compiler.
- Executables and debug information leave out variables that only compile-time code uses.
- `get_type_table()` lists the same types in the same order with `-cache` as without.
- A build program that reads calls of a macro that calls itself no longer runs out of memory.
- With a cache, a `#run` or a library constant made by one is no longer reused after a variable changed.
- With `-cache`, procedures no longer keep constants and types a `#run` made before a file it reads or calls changed.
- With `-cache`, changing a build option such as `arithmetic_overflow_check` takes effect in the program's own procedures.
- With `-cache`, a `#location` in another file follows lines that moved.
- Building two tests or examples of the standard library with one `-cache` folder no longer mixes their procedures.
- With `-cache`, a project's module replaces the library's in library code compiled earlier.
- The default of a `$` parameter no longer takes a value worked out for another procedure of the file.
- Two `#run,host` in inserted strings each give their own value in a cross build.
- Compile-time code can free a fiber that started another one.
- A polymorphic procedure or struct may have any number of instances; only endless recursion errors.
- Inserting code that names a local into a constant is an error, not a crash.
- A variable and a constant of one scope sharing a name is a redeclaration error, not a crash.
- A macro, `#insert` or `#if` cannot declare a constant whose name its block already used from outside.
- A compile error in a cross build no longer crashes jaic, nor does rebuilding with a warm cache.
- A variable's or member's anonymous enum values can be written by bare name, also inside the struct's procedures.
- A bare flags member is found for a parameter whose enum nothing else had named yet.
- A lambda with a block body, such as `x => { return 2; }`, gets its result type from `return`.
- Every `#modify` block of a procedure or struct runs, `#modify name` calls `name`, and `#modify check(T)` rejects on false.
- An error in a procedure `#modify` runs is reported at its line, not at the call.
- `push_context` copies a context given by value and takes the literal `.{...}` as a `Context`.
- `#no_padding` drops only trailing padding; members stay aligned unless they say `#align`.
- `#run,host` runs in a struct, macro or block with `using`.
- `compiler_modify_procedure` accepts a procedure whose body uses `#compile_time`, `#this` or `#place`.
- `compiler_wait_for_message` returns null after the last `.COMPLETE` instead of repeating it forever.
- Build programs read complete `structs`, `subexpressions` and syntax nodes, also with `-cache` and in a later `#run`.
- A function whose last `case` ends in `#through` gets the warning about paths without a return value.
- `cast,no_check(float64).25` compiles, and a no-break space right after a name ends it.
- An optimized `-shared` build writes a library instead of asking for `main`.
- C calls pass float structs that `#align` pads, on Arm, as C does.
- On x86-64, C calls no longer spend a register on a struct's padding.
- On i686, C calls pass over-aligned structs where C expects them.
- macOS arm64 programs with over 8 MiB of constants, such as a font, no longer crash or fail to build.
- On arm64, C calls pass 16-byte-aligned structs in the registers and stack slots clang uses.
- `jaic -interp` can pass any procedure to native code and passes Apple arm64 float structs on the stack correctly.
- Libraries and programs built by different backends agree on procedures with many results.
- Indexing a view with a negative count fails the bounds check on every backend.
- On Apple arm64, `-backend direct` passes packed float structs on the stack as C does.
- On Windows, relative source paths and `#filepath` work where real paths cannot be resolved, as in sandboxes.
- `#target_features` procedures now get SIMD table lookups and SHA instructions from inline procedures.
- With LLVM, a program builds to the same bytes whatever the number of threads.
- Compile-time code that asks for more memory than exists gets null; the editor and `jailint` no longer hang.
- Compile-time code that calls `fork` or `forkpty` no longer mixes up the processes' memory or hangs.
- A static library named `alpha` is written as `alpha.a`, where `#library` finds it.
- A linker that exits 0 without writing the program is now an error.
- An invalid build option value names the field instead of reporting an internal error.
- Errors about a `+Plugin` argument name the plugin and the option at fault.
- A call that two imported modules both answer says how to name one import, not to rename a procedure.
- Errors for a rejected polymorphic overload, a keyword used as a name and a mismatch under `cast` say why.
- An optimized profile inlines again in the workspaces a build file creates.
- `compiler_get_nodes` keeps names and types after a `#run` has printed or written.
- A constant `0.0` or `""` after `&&` or `||` is no longer true.
- Casting a fixed array to a view of another element type is an error, not garbage.
- `name=` in a multiple declaration can no longer write an argument or iterator.
- `unused_variable` suggests `_` for an unused result of a call instead of leaving it out.
- `x << 256` on a narrow integer gives zero, not `x`.
- `cast(bool) 0.5` is true, like the same value in a variable.
- Negating a typed constant wraps to its type, as negating a variable does.
- Code that steps back from one past a local now reads the local, not garbage.
- An `#asm` `Code` operand no longer reads a macro’s local of the same name.
- An `Any` of a variable points at it when a later argument is a call, not a copy.
- Many more errors say why and suggest a fix, including `??`, `^T` and missing members.
- A global initialized by a `#run` without a value is no internal compiler error.
- `float32` constants fold in `float32`, and `cast,force` converts typed constants between sizes.
- Programs a build script builds show their warnings and honour denied rules.
- A constant integer plus a constant pointer moves by whole elements.
- `type_of(null)` is `*void`.
- Baking a type leaves the other `$` parameters to the call.
- A destroyed workspace writes nothing and sends no messages.
- `-add`, comments before `-run`, `provide_import` relative paths and `-link_arg -rpath` work.
- `-interp` sets `PWD` to the folder it was started in.
- Two Windows builds of one program write the same bytes.
- Control characters in source lines and messages are shown, not sent to the terminal.
- The module cache skips code holding `Code` values and removes only folders it made.
- `-backend direct` returns second results and passes stack arguments correctly on Windows x64 and arm64.
- `-backend direct`: a function breakpoint stops at the procedure's first statement.
- Windows programs link data that a static system library defines.
- Optimized static libraries built separately link into one program.
- Types and variables over 4 GiB keep their size in optimized builds.
- `#program_export` on a global variable exports it; on a constant, local or member it is an error.
- A `$$v: u64` parameter no longer accepts a type or procedure, so an overload taking a `Type` is chosen. (#118, @DeliciousLines)
- Programs with many overloads of one name check faster.
- `#run` results and compile-time constants keep all of a heap block they point into.
- A `defer` no longer sees variables declared below it.
- Call arguments are evaluated in the order they are written.
- A second `remove` in one iteration of a loop no longer writes outside the array.
- `it` is a copy in a loop whose body calls an overloaded operator.
- **Breaking:** converting a procedure to a pointer other than `*void` is an error.
- **Breaking:** an enum needs a cast to become a 128-bit number.
- **Breaking:** `#if ==` rejects repeated cases and cases of another type.
- **Breaking:** `using,only` rejects names that its enum or struct does not have.
- A misspelled target such as `x86_64-linux-gnuu` is an error instead of building for the nearest one.

#### Standard library

- On macOS, writing to a child process that closed its input no longer kills a threaded program.
- `free_csv` no longer crashes on a borrowed row's empty cell with a pointer default.
- `write_archive` refuses long link targets, names and times before writing any output.
- `read_archive` no longer reads a TAR whose first name starts with `PK` as ZIP.
- `Archive.extract` checks deep paths quickly, and refuses names over 65535 bytes or 2048 deep.
- `from_toml` rejects a number too large for `float32` instead of storing infinity.
- `Extensions/Time` keeps all-year POSIX summer time through the new year east of Greenwich.
- `from_json` refuses a `Json_Source` count outside its buffer instead of writing out of bounds.
- `from_query` and `from_param` read `enum_flags` values.
- `Extensions/Time.time_zone_system` reads a `TZ` naming a file, such as `:/etc/localtime`.
- A repeated variant tag key follows `duplicate_keys`: an error, or the last one wins.
- `Regex` searches with large patterns no longer use hundreds of megabytes.
- `Regex.parse` no longer fails on words like `[yé]es` that its pattern matches.
- Case-insensitive `[[:^lower:]]` and similar `Regex` classes no longer match letters.
- `Regex` searches no longer take quadratic time when a required byte is far ahead.
- `Extensions/Time.parse_format` rejects `AM` or `PM` and repeated fields that contradict the rest.
- `to_json_value` keeps what `json_write_raw` writes as its value, not as a string.
- `Extensions/Time.parse` reads back offsets and zoned times 24 to 25 hours from UTC.
- Untagged variants report syntax and depth limit errors as `.SYNTAX` and `.LIMIT`, not `.TYPE`.
- `Extensions/Time.parse_format` reads `GMT`, and `UTC` or `GMT` after a zero `%z` offset.
- Decoding nested untagged variants no longer takes time or message size exponential in the depth.
- `Extensions/Time` differences rounded to weeks keep the weeks below months and years.
- `to_toml` refuses a `Toml_Datetime` with no kind in an array, not writing `{}` or crashing.
- Refused JSON, or freeing TOML, no longer frees defaults an enclosing struct declared.
- Freeing decoded JSON or TOML no longer frees a fixed array's default strings.
- `+Check` accepts correct bindings for C++ `wchar_t`, `long double` pointers and variadic functions.
- `Iprof.select_parent` moves the highlighted row to the parent too.
- `Iprof` manual mode's first update no longer charges the whole frame to the zones.
- `Sort.sort_by_key` and `Extensions/Io.read_all` report running out of memory instead of crashing.
- `add_linker_arguments` reports running out of memory instead of crashing.
- `Extensions/File.read_all` returns `.OUT_OF_MEMORY` instead of crashing.
- `Extensions/Hash_Map` reports a failed scratch allocation instead of crashing.
- `sprint`, `tprint`, `join`, `replace` and `path_join` report running out of memory instead of returning "".
- `rpfree(null)` does nothing before initialization instead of aborting.
- Memory viewer updates no longer crash on an empty stack trace.
- Memory viewer updates no longer stall after many allocations.
- A running memory viewer sees a program's next run on Linux and macOS.
- rpmalloc allocations no longer slow down sharply as the number of live blocks grows.
- rpmalloc `.DESTROY_HEAP` frees the blocks still allocated from the heap.
- `Debug` assert handlers stop in an attached debugger on a failed assert.
- After `Debug.init`, a failed assert asks or aborts instead of only printing and continuing.
- `Extensions/Io` on Windows: sockets and files keep working in a later `io_run` and on other threads.
- `Extensions/Io` on io_uring no longer drops connections accepted ahead when `io_run` ends.
- `Regex.compile` refuses thousands of stacked repetitions instead of crashing.
- `Iprof.draw_graph` keeps the open call graph's zone when the mouse is not on the graph.
- `+Check` accepts `u8` or `s8` for C++ `char`, and types from C++ namespaces.
- A `Pool` used as `context.allocator` before `set_allocators` asserts instead of overflowing the stack.
- Linux `System.get_number_of_processors` counts physical and performance processors, not all logical ones.
- `Subtitles` loads a script with very many sections without slowing down quadratically.
- `Io.close(listener, now = true)` on io_uring releases the port when nothing is waiting in `accept`.
- HTTP/2 servers survive late trailers on a reset upload, and reset an overlong body before the handler reads it.
- Windows IO and `Web` parallel rendering no longer skip required calls when assertions are off.
- A timed-out Postgres pool health check no longer leaves other borrowers waiting for the returned connection.
- Statements a pool borrower prepared under its own names are dropped before the next borrower.
- The HTTP/2 server no longer queues bodyless answers without limit for a client that doesn't read.
- Closing an HTTP client response while it is evicted no longer uses it after it is freed.
- `Web` templates require `Html` in `srcdoc`, `style`, `http-equiv` and SVG animation attributes.
- WebSocket connections no longer grow their buffers in a reader's or writer's temporary or arena memory.
- TLS streams no longer keep read-ahead bytes in the reading fiber's temporary or arena memory.
- Closing a Postgres listener from a canceled fiber waits for it instead of freeing it in use.
- Postgres connections, pools and listeners no longer keep state in the calling fiber's temporary or arena memory.
- `Extensions/Io` no longer keeps timers, resolver jobs or threads in a fiber's temporary or arena memory.
- `Extensions/Io` on epoll and kqueue no longer hangs on a number reused after a close on another thread.
- `Extensions/Web` `compact_js` no longer deletes lines after a regex that follows `=>`.
- `Extensions/Web` `check_links` reads only tag attributes, decodes entities and no longer misses links.
- `Io.close(x, now = true)` outside `io_run` closes instead of crashing.
- `write_last_chunk` refuses a `Host` trailer written by hand, as documented.
- The HTTP client applies `.` and `..` segments in relative redirects.
- Postgres migrations from a folder that does not exist are an error, not an empty list.
- Closing a Postgres pool while a fiber waits in `acquire` no longer reads freed memory.
- Postgres `cancel_query` gives up after `cancel_timeout` instead of waiting on a silent server.
- Managed Postgres keeps its Unix socket private to its user, so other local users cannot log in.
- `Protobuf`: freeing a repeated message extension with strings no longer aborts.
- `Extensions/Tls` writes queued behind a failed send report the failure instead of success.
- Postgres `sslmode=verify-ca` without a root certificate is an error, not a connection that accepts any host.
- Clips pushed by custom `Extensions/UI` painting stay inside the surrounding scroll views.
- The down arrow in a `GetRect` text input keeps typed text.
- On X11, dead keys and compose sequences type their character, however long the result.
- On Windows, `set_window_rect` sizes windows with a custom title bar correctly.
- Audio output on Windows no longer shuts down COM on the thread that closes it.
- `Extensions/Audio` keeps playing with large chunk sizes and with short queue buffers.
- Freeing a shared `Text_Edit` leaves no view attached to its old text.
- `Simp` loads a font with a newer substitution table without its features.
- `Simp` leaves out a font's damaged or unfamiliar substitutions instead of stopping the program.
- On Linux, closing a window with a `Simp` pixel read pending no longer asserts.
- On Windows, typed emoji arrive as one character and Ctrl+Backspace types nothing.
- On Windows a mouse button released outside the window is reported, ending drags.
- `Sound_Player` ends a damaged `.ogg` stream and logs it instead of exiting.
- Closing both panes of a floating dock window at once no longer crashes.
- `scroll_to` reaches far rows of a `virtual_list` whose rows differ in height.
- On X11, `get_window_moves` gives screen coordinates under a window manager.
- `Simp` loads grayscale images with `srgb = true`.
- A node's `opacity` in `Extensions/UI` also fades images and GPU views.
- A tab in SDF text is four spaces wide, as in other text.
- Web programs see `mouse_wheel_delta` and horizontal scrolling.
- `GetRect` dropdown lists work inside subwindows and block what is under them.
- `GetRect` vertical scrollbar thumbs start at the top.
- Clicking beside the `GetRect` colour picker circle no longer holds the pointer.
- A `GetRect` button no longer stays pressed after a click within one frame.
- Buttons inside a `GetRect` subwindow, and its close button, can be clicked.
- `font_metrics` follows `set_scale`.
- `resize` with `.BOX` averages evenly at large downscaling ratios.
- `decode_ico` returns an error for a truncated DIB header instead of failing a bounds check.
- `Extensions/UI` editors handle invalid UTF-8, tabs after accents and moves after undo; read-only ones ignore undo.
- Closing a second `Extensions/UI` window with a popup open no longer corrupts memory.
- An `Extensions/UI` tooltip goes away when its widget is removed.
- `Extensions/Args` reports a bad field note at your struct, not inside the library.
- `rgb_to_hsv` no longer returns hue 360.
- Unreadable clipboard data, such as another program's image, returns an empty string and logs.
- The Http server drops clients that send or read more slowly than a configurable minimum rate.
- A pooled Postgres connection no longer passes settings, locks or temporary tables to its next borrower.
- `create_process` logs the program and the system's reason when it cannot start it.
- `Io.connect_unix` refuses at once when the listener's backlog is full, instead of hanging.
- `Mail` encodes sender and recipient names outside ASCII.
- `Mail` sends only the address in the envelope, refusing text that would add SMTP parameters.
- `Extensions/Http`: empty lines before a request no longer hold a server connection past `header_timeout`.
- `Extensions/Tls`: a server with `client_auth` refuses client certificates revoked by `crl_pem`.
- `Extensions/Io`: a closed socket or file can no longer reach whichever one reuses its number.
- `Extensions/Http` reads a server's answer while uploading, so an early refusal isn't lost or waited out.
- Reading an `Http` response into temporary storage no longer crashes the next request, and small bodies don't leak.
- Postgres refuses `service`, `requirepeer`, nameless `verify-full` and COPY queries instead of misbehaving.
- `Jai_Lexer` reads escapes, notes, numbers, here-strings and non-ASCII names as the compiler does.
- `Program_Print` keeps the result names of `return name = value`, cast modifiers, quoted notes and `#as`.
- Files, `Simp` images and `Extensions/Audio` Vorbis work with long and non-ASCII Windows paths.
- Containers assert when an allocator misaligns storage for a type aligned above 16 bytes.
- Managed PostgreSQL starts on Windows when an elevated user has no rights of their own on its folders.
- `Curl` declares its polling, WebSocket and URL flags, and `harfbuzz` its version.
- On Windows, moving the pointer over a window no longer fails with a cast overflow. (#113, @max3a3)
- In the browser, `load_asset` follows redirects and sends cookies, so it works behind Codespaces port forwarding. (#112, @max3a3)
- In the browser, a resized canvas updates `webgpu_canvas_size` and appears in `get_window_resizes`. (#111, @max3a3)
- A program no longer inherits the files, sockets and pipes its parent has open, which kept ports taken.
- An Android app no longer goes blank when the system recreates its activity, as on a font-scale change.
- An Android app no longer crashes when using a window the system has just taken away.
- Threads can search with the same large `Regex.Static` pattern at once; before, results were wrong or the program crashed.
- `Regex` no longer breaks on later calls after one that was given `,, temp`.
- `Extensions/File` atomic writes and overwriting `copy` keep symbolic links, and atomic writes keep the file's permissions.
- `Extensions/Testing` compares integers with floats by value, without rounding.
- `Http` ends a response whose last transfer coding is not `chunked` with the connection, and honours `close` among other words.
- A WebSocket server no longer makes clients drop their compression context after every message.
- `Pg.each` fetches every column its loop body can read, whatever the loop variable is called.
- `Socket` on Android has the TCP options and interface names it has on Linux.
- On Android, `print` and `log` write to logcat, and programs that use `Extensions/Io` load.
- Window, clipboard, input and mail code, and several bindings, compile for 32-bit Linux and WebAssembly.
- `Extensions/UI` text is sharper and evenly spaced, and labels line up with their icons.
- `Extensions/UI` windows keep drawing after resizing back to their previous size, and set the mouse cursor on regaining focus.
- An idle `Extensions/UI` program on macOS sleeps until an event or timer.
- In `Extensions/UI`, a trackpad scrolls by its own distance, and a mouse wheel notch by three lines.
- On macOS, Escape reaches a focused text field again.
- Labels inside `show` and `each` branches no longer draw as an ellipsis.
- A program using `Gamepad` closes again on Ctrl+C and `SIGTERM`.
- On Linux, a missing graphics adapter error says to install a Vulkan driver.
- `run_app` windows and engine games fill the screen under gamescope, as on the Steam Deck.
- The memory debugger's leak report no longer hides leaks behind false pointers on 32-bit targets.
- `BuildCpp` output move failures name both files and say whether another process holds them.
- A Linux program that imports `Clipboard` without using it starts on a machine without libX11.
- An array accepts one of its own elements, and `Table` and `Hash_Map` their own keys and values, while growing.
- `break` leaves a loop over a `Bucket_Array`, not only the current bucket.
- `Thread_Group` no longer loses work at shutdown or when a worker stops, and several threads can wait for one.
- Floats from 2^53 up to 10^17 print their value, not ten or a hundred times it.
- `Deep_Copy` copies fixed arrays and very deep data, and keeps longer data sharing an address whole.
- `+Iprof` no longer crashes programs with several threads or deeply nested zones.
- The memory debugger no longer stops programs that reuse arena memory or reallocate on several threads.
- `run_command` no longer reports a program that has ended as timed out.
- `Debug`'s assert handlers can be installed, and its crash handler runs on stack overflow on Linux and macOS.
- `polar_decomp`, `to_euler`, `angle_between`, `from_rotation_arc` and far raycasts are accurate in edge cases.
- `Soa` stores the members of unnamed structs and unions.
- `calendar_to_iso_string` writes at least four digits for the year.
- `calendar_to_apollo` returns the right time for 1969-12-31 23:59:59 instead of zero.
- `Extensions/Archive` reads back very compressible files it wrote, with the default limits.
- `Extensions/Gltf` limits what accessors sharing bytes can expand to.
- Printing or `to_json` of a value that reaches itself ends instead of crashing.
- The `Extensions/Protobuf` writers end instead of crashing on a message that contains itself.
- `Extensions/Web`: values in `href` and other URL attributes can no longer make `javascript:` URLs.
- `Wav_File` reads PCM files written as `WAVE_FORMAT_EXTENSIBLE`.
- `from_toml` applies `max_depth` to ignored keys as `parse_toml` does.
- `to_s128` of a `u64` with the top bit set keeps its value.
- The Tls client checks the host only against a certificate's DNS names and refuses names with a zero byte.
- A Tls server with `client_auth` runs `verify_proc`, and a certificate that fails says every reason.
- `mail_send` dates each message, encodes subjects outside ASCII and refuses line breaks in attachment names.
- Postgres login checks that the server knows the password, and pools never reuse a connection with unfinished work.
- Postgres `copy_in` no longer hangs on many notices, and refuses anything but `COPY FROM STDIN`.
- Postgres `migrate` applies scripts that change `search_path`, and refuses to run inside a transaction.
- Reading a binary Postgres value as another type converts it or fails, instead of giving a wrong value.
- `Io.read_file` reads files without a size, such as those in `/proc`, and paths with a zero byte are refused.
- `io_run` ends when a canceled fiber starts another, and pipes can be closed while a read waits.
- An Http server closes on `Connection: close`, and a download is no longer cut off when the client keeps sending.
- An Http server routes absolute-form targets, answers 404 for a folder and limits what pipelining clients make it hold.
- The Http server refuses over HTTP/2 the hosts, targets and headers it refuses over HTTP/1.1.
- The Http client returns a response that arrives before the upload ends, over HTTP/1.1 and HTTP/2.
- The Http client keeps the path for a query-only redirect, and sends no `Proxy-Authorization` to another origin.
- The Http client no longer takes an idle connection's stray data for the next answer.
- Protobuf `to_json` and `to_text` handle deeply nested `Any` values, and the generator reads all default values.
- A Grpc server reports its own limit and decoding errors instead of `CANCELLED`.
- `Sound_Player` frees streams that played past either end and starts one at the `rate_scale` it was given.
- X11 keys and gamepad buttons no longer stick or let go when the layout, focus or window changes.
- On X11, text arrives in any script, and keypad and non-Latin keys report key codes.
- Closing a `Simp` window in the middle of a frame no longer ends the program on Linux.
- GetRect text inputs draw their caret and selection, scroll long text and refuse a paste that does not fit.
- Typing into a GetRect slider no longer blocks other widgets, and input fed early reaches the same frame.
- `Simp` draws glyphs larger than an atlas page, and `Extensions/Font` no longer crashes on huge sizes or damaged files.
- `Extensions/UI` keeps the focused widget when you switch windows, and AltGr types characters without running shortcuts.
- `Extensions/UI`: Shift+click extends the selection, and the editor scrolls sideways to its widest line.
- `Extensions/UI`: removing a menu's widget or a dragged tab no longer crashes, and tab drags follow the zoom.
- A `Treemap` display lays out again after its sizes change.
- `Extensions/Archive` reads symbolic links in ZIPs, ZIPs written to a pipe and TARs with a `./` entry.
- `Extensions/Archive` extraction refuses a symbolic link that leaves the folder through another link of the archive.
- `Extensions/Archive` writes ZIPs that streaming readers can read, and TAR folders whose files can be opened.
- `gltf_load` accepts KTX2 and WebP textures, compressed meshes, morphed texture coordinates and normalized animation values.
- `gltf_load` rejects rotation keys that are not unit quaternions, and materials whose texture coordinates are missing.
- TOML decoding leaves a pointer null when its key is absent, and reads `[[x]]` into untyped fields and maps.
- JSON decoding into a `Table` keeps keys with escapes when the value has escapes too.
- `scan2` reads every value its target can hold, up to 128 bits, and refuses larger ones.
- `Text_File_Handler` skips a UTF-8 byte order mark instead of reading it as part of the first line.
- `Text_Buffer` accepts a view of its own text in `insert`, `replace` and `set_text`.
- `Regex` no longer reports empty matches inside a character, or hangs on a pattern such as `(a{0}){1000000}`.
- `Time.parse_format` uses `%Z` to choose between the two readings of a repeated wall time.
- `Args` completes `--option=value` in bash and rejects `nan` for a number with `@range`.
- `Extensions/Testing` properties, comparisons and snapshots work with unions, and show differences in line ends.
- `Extensions/Fuzz` fills one member of a union, and fails for an `--only` name that no case has.
- `executable_formats` has the right ELF `ORDERED` and `EXCLUDE` flags and Mach-O's reserved fields.
- An `Http` response's own `Date` and `Server` headers replace the server's instead of being sent beside them.
- A `Grpc` call that cannot reach its server says why in its status message.
- A `Simp.Bitmap` filled in by hand, with `stride` 0, uploads and saves as tightly packed rows.
- In the browser, `load_asset` reads files with `#`, `?` or `%` in their names.
- `make_image` and `resize` in `Image` return an empty image for sizes whose byte count overflows.
- ZIP archives write and read each entry's modification time.
- `parse_arguments` takes a negative number such as `-5` as a free argument.
- Text at huge sizes no longer renders, at gigabytes each, glyphs the atlas cannot hold.
- Extensions/Geometry finds where nearly parallel segments meet instead of reporting them apart.
- On Windows, a working folder too long to start a program in is logged as the reason.
- Windows: compile-time code in two workspaces can capture process output at the same time.
- The kvdb example opens logs over 1 GiB and accepts a SET64 of the largest value.
- Removing the same entry twice in one `Table` or `Map` loop asserts instead of miscounting.
- `Program_Print` writes files that share a name to separate outputs.
- `print_vars` and `Program_Print` write `1.5` as `1.5`, not `0.00000015e7`.
- Erased cells in `Extensions/Terminal` no longer keep underline or inverse.
- `Treemap` shrinks borders wider than a small item instead of aborting.
- The `game2d` example follows the window when it is resized.
- `X11.init_global_display` creates its input context.
- The `music` example shows lyrics sooner for a positive `[offset:]`, as LRC files mean.
- `set_value_from_string` reads a string that holds a quote written `\"`.
- `scan` reads `%b` when punctuation follows the value.
- `quick_sort` sorts by a string key.
- Stripping the extension of a path that ends in `..` leaves it whole.
- `delete_directory_tree` no longer empties what a link points to, however the link is named.
- UI text editors no longer leave the caret inside a UTF-8 character and corrupt it.
- Protobuf: `merge_json` and `merge_text` keep working when a child message was decoded on its own.
- Protobuf: `from_json` and `merge_json` fail with `.MISSING_REQUIRED` when a required field is missing, like `decode`.
- `@property` takes types that reach themselves, and reports string arguments as they were before the property changed them.
- Postgres filter functions such as `Pg.lower` and `Pg.if_some` always become SQL, and are compile errors outside a filter.
- Postgres filters keep float and `u64` literals exact.
- Postgres: `Pg.each` sorts correctly by a column that the loop only tests for null.
- Postgres: `%%` inside a quoted string in `Pg.sql` is one percent sign.
- Postgres string parameters compare with `citext`, `inet` and other columns by the type of the column.
- Large `u16` and `u32` Postgres parameters no longer fail.
- Postgres typed queries get nullable columns right with `rollup`, `cube`, `union`, outer joins and CTEs; run `prepare` again.
- `Program_Print` no longer prints an extra `#foreign` after a variable's `#elsewhere`.
- `Default_Metaprogram` accepts a folder in `-exe`, as `jaic` does.
- `Extensions/Args`: the missing help text warning points at your struct, not into the library.
- Temporary storage and pools align to 16 bytes, so optimized `float128` code no longer crashes.
- `read_entire_file` reads `/proc` files instead of returning an empty string.
- On Windows, a broken directory link no longer fails a recursive walk.
- A held `Keymap` binding with modifiers no longer ends when another key is released.
- On Windows, crash reports and `Debug` find symbols beside a moved program or DLL.
- `replace_process` on Windows runs the program and ends with its exit code.
- `run_app` closes its window when it returns.
- `Simp.update_window` no longer fails on a minimized window.
- X11 windows have UTF-8 titles, keep their cursor, and refuse sizes too large.
- `Extensions/Web` rejects string holes in event handlers, and `check_links` handles relative links.
- Over HTTP/2, `Extensions/Http` bounds queued replies and handlers and refuses bad header values.
- The HTTP client closes idle connections and sends `Host` and `User-Agent` once.
- A WebSocket ping crossing a close no longer fails the close.
- TLS `root_must_be_self_signed` follows every issuer to a self-signed one.
- `Extensions/Io` ignores finished fiber handles and reports failed lookups instead of misbehaving.
- `File.file_open` refuses to open a folder for reading.
- An interpreted program's text reaches a Windows console correctly.
- Damaged WAV, ICO, ELF and Protobuf input is reported instead of trapping.
- `format_int` padding, huge `Text_Buffer` erases, CSV byte order marks and UUID prefixes are fixed.
- `Time.parse_format` reads negative years, and packed normals keep extreme vectors' directions.
- Geometry fixes: BVH queries, transformed spheres, degenerate triangles, huge `Spatial` boxes and `ldexp`.
- Arena, pool and temporary allocators no longer corrupt or leak memory in edge cases.
- `thread_is_done` wakes every waiter, and long thread names are cut to fit.
- Gamepad mappings with extra buttons and qualifiers are accepted.
- `Pg` tools read `managed-version` from `jacket.toml`.
- An Android program can import both `Socket` and `POSIX`.
- Windows and macOS calls no longer vanish with `ENABLE_ASSERT = false`; `run_command` returns again.
- File_Watcher keeps watching a folder made again after another was moved away.
- On Windows, deleting a watched folder reports it removed instead of failing the whole watcher.
- On Windows, walking a folder on FAT32 or exFAT lists its files again.
- On Windows, account and thread names stay as written when the current folder is long.
- On Windows, `file_read` on a pipe or console no longer returns early.
- On macOS, programs started from several threads no longer hold each other's pipes open.
- `formatInt` pads to any `minimum_digits` instead of stopping at 64.
- A pooled Postgres connection that first waits for a notification no longer hears the last borrower's.
- The HTTP server counts body bytes that arrive with the request head toward `min_data_rate`.
- A reader or writer of a closed TCP stream stays closed on 32-bit targets.
- `run_command` no longer aborts a program that ignores `SIGCHLD`.
- `copy_directory` and `Extensions/File` `copy_tree` no longer copy a folder into itself through a link.
- `Extensions/File` `copy` with `overwrite` removes what it wrote when it fails.
- On Unix, recursive folder creation no longer splits a name at `\`.
- `run_command` uses no processor time while a program that closed its output runs on.
- `write_to_process` writes all of its data when a signal interrupts it.
- `create_process` and `run_command` refuse text with a zero byte instead of cutting it short.
- `json_read_signed` checks positive numbers against `low` and negative ones against `high` too.
- A test that frees a block after a failed `realloc` no longer fails as a bad free.
- `Extensions/Tls` `write_some` no longer sends bytes twice when a timed-out write is repeated.
- `Extensions/Postgres` with `sslmode=prefer` connects without TLS when the handshake fails, as libpq does.
- `frac` and `fmod_cycling` no longer return the end of their range for tiny negative values.
- `Extensions/Toml` `[[x]]` headers replace a `[] T` field's default instead of adding to it.
- `file_read` on Unix reads what was added to a file after its end was reached.
- `Extensions/Io` named pipes work with `read_file` and `write_file`, and wait for their other end.
- `Extensions/Io`: closing a socket on another thread wakes the fibers that wait on it with `.CLOSED`.
- `Extensions/Io`: after a write in `.APPEND` mode, `position` is the end of the file.
- `h2_connection_window` limits what an HTTP/2 client sends ahead of the handlers over all streams.
- `Mail` folds long recipient lists, subjects and names, so servers do not refuse the line.
- A window created while `context.allocator` is temporary storage no longer leads to overwritten memory.
- `Simp.pixel_read_is_done` no longer stays false for ever on drivers that wait for a flush.
- `Gamepad` uses the next controller when one cannot be opened, instead of ending the program.
- On Linux with ALSA, sound that runs dry for a moment goes on without an error.
- Programs that print or allocate are smaller, and `print` and hash tables are faster.
- `pow` with a negative whole exponent rounds once, so `pow(10.0, -22.0)` is `1.0e-22`.
- `Extensions/Terminal` supports insert mode, tab stops a program sets, and turning line wrapping off.
- `Extensions/Image` reads a JPEG with a stray byte between its segments.
- A scrolled-back `Extensions/Terminal` view stays on its text while output arrives.
- `Extensions/Terminal` sends F1 to F12 and Shift+Tab.
- Closing an `Extensions/Terminal` session lets a shell save its history before it is ended.
- A popup of `Extensions/UI` opened while another closes stays open.
- `Extensions/UI` no longer reads freed memory when a text is set to part of itself.

#### Bindings

- On Windows, `SDL` has Windows' own `long`, `wchar_t`, `SDL_RWops` and `SDL_AudioCVT` layouts.
- `Bindings_Generator` binds a wide `long double` in records and pointers instead of stopping.
- `ImGui` destructors link on Windows; generated C++ destructors named a symbol no library has.
- `Bindings_Generator` keeps C's values for grouped macros, constant arrays, record constants and negative casts.
- Bindings pass a parameter whose type is a typedef of an array, such as `jmp_buf`, as a pointer.

#### Tools and editors

- `jacket toolchain add` run twice at once, or interrupted, no longer leaves incomplete files.
- A second `jacket upgrade`, even `--check`, no longer deletes a running one's files.
- `jacket clean --user-cache` no longer deletes your own files in `JAIC_CACHE_DIR` or `JACKET_TEST_DEPS_DIR`.
- A `jacket upgrade` that cannot put the old files back keeps them and says where.
- `jacket test --interp` runs unit tests in their root's folder, as a native run does.
- `jailint`'s `double_free` no longer counts a stored argument as freed with its storage.
- `jailint`'s `shadowed_local` no longer reports a name that `a:, b = f();` assigns.
- gdb knows a global variable of an LLVM-built program by its name.
- `jaic` never overwrites a source file it read or a `<name>.o` you keep, and concurrent builds don't collide.
- A Linux link missing a system library now names the packages to install.
- `jacket dep remove` keeps uncommitted and unpushed work, and `jacket dep` commands run one at a time.
- `jacket watch` builds again after edits in import folders outside the project.
- `jacket test`, `bench` and `doc` refuse a project whose `[toolchain] version` is another release.
- An output folder that holds the project is refused; `jacket clean` removed your `out/`, `cache/` and `run/`.
- `jacket test` and `jacket bench` find modules in the project's `modules` folder.
- `jacket test --interp` reports a file that does not compile once, not as every test failing.
- `jailint --fix` no longer adds `#load` lines to a test file it fixes.
- `jacket migrate --apply` handles files loaded from another repository or a submodule.
- A playground program that waits for the page, such as with `load_asset`, no longer fails.
- `jacket doc --check` runs the editor blocks, so one that no longer compiles fails it.
- `jacket doc` sites fit 320 pixel screens, and short examples keep line numbers beside their lines.
- `jacket test` reports a broken declaration that nothing in a doc example calls.
- `--help`, `--version` and listings no longer panic into `| head`; a full disk fails.
- `jacket doc --check` checks `program=` blocks in `console-files` too.
- `jacket run --target android`, `ios` or `web` says to use `jacket build`, not that the target is unknown.
- `jacket build -os` names the output folder after the CPU being built for, not this machine's.
- The language server matches a fresh check after an edit: no stale types, faded code, lost hovers or missing errors.
- `jailsp` no longer reports names a build program adds late, or ambiguous overloads on arguments of unknown type.
- A script no longer shows its own errors while the build that holds it still runs.
- The language server's diagnostics and completion no longer stall under continuous requests or rechecks.
- The language server recovers its diagnostics and highlighting after a build file that failed at compile time is fixed.
- Hover and go to definition on a polymorph's `$T` list every instance's type.
- `compiler_report` in a `#run` shows its errors, warnings and notes at the place they name.
- An untrusted workspace runs the shipped standard library's `#run`s, so `Vec2` and structs holding it keep their types.
- Code after a `switch` whose last case ends in `#through` is no longer faded as unreachable.
- Checking or linting for another OS runs compile-time code that reads files.
- `unused_parameter` no longer reports a `using` parameter whose members are used, and reports one that a local shadows.
- `jailint` judges declarations and parameters under `#if`, and finds more in unit test files.
- `jaifmt` writes a named return inside a list as `-> a: int`, not `-> a : int`.
- `jacket check` accepts a library whose `module.jai` has `#module_parameters`, and no longer warns that it writes no output.
- `jacket dep` shares what a workspace member's own `[dependencies]` require when a program takes only that module.
- `jacket test --os android` runs the test of `Extensions/Android_App`.
- `jacket` and `jaic` no longer replace a symbolic link with a file when rewriting it.
- Errors from `jacket build` and `jacket run` suggest `jacket` commands, not `jaic` ones.
- A damaged module cache file is no longer read; what it held is compiled again.
- `jacket test --changed` that selects no test succeeds with a note, not an error.
- `jacket test` refuses a `[test] paths` entry outside the project.
- `jacket new` and `dep add` refuse names Windows reserves, such as `CON`.
- A file not open that returns to its earlier text on disk loses the old error.
- "Extract into variable" declares the type the value has in place, or is not offered.
- "Add missing fields" leaves out fields it has no value for, instead of writing invalid code.
- "Convert ifx to if/else" is not offered when the new variable would hide one it reads.
- Renaming a `$T` polymorph variable also renames it inside `#modify`.
- Rename is refused when an unchecked `#if` branch also writes the name.
- VS Code: *Download Toolchain* for the installed version keeps it instead of failing on Windows.
- Parameters of procedures without a body are coloured and hovered as parameters.
- "Extract into procedure" is not offered after `using`, where it lost names.
- A file closed without saving can be opened again; its edits reach the program.
- Web, Android and iOS builds are ignored by git and removed by `jacket clean`, like other builds.
- Interrupting `jacket dep` waits until a half-made change is undone.
- `jacket build --target web` gives programs in different folders separate sites.
- `jacket toolchain add` sysroots link libraries inside the sysroot, not to host paths.
- Ctrl-C during a `jacket watch` build no longer reports the build as failed.
- `jaifmt` no longer indents a continued line further on every run when a comment starts the statement.
- `jacket run -interp` with a build file runs the program it builds, instead of nothing.
- lldb shows `u8` and `s8` values as numbers, not characters.
- `jailint` lifetime rules no longer report a local's field that was freed and then given a new value.
- In the browser, a second mouse button, AltGr characters and a last line without a newline arrive.
- The playground's `current_time_consensus()` gives the real time.
- `dep remove` refuses while a workspace member takes the dependency, and `dep check` reports leftovers.
- A docs site page’s outline no longer jumps while a long page loads.
- `jailint` no longer panics when a procedure stores a parameter's address outside itself.
- `jacket test --interp` no longer counts compiling a module against the limit of its first test.
- On Windows, `jacket test --list` shows inserted tests after their file's own.
- Windows: `jacket` messages name installed tools without the `\\?\` path prefix.
- `jacket dep add` no longer calls a `git://` address a local path.
- `jacket doc` source links work for libraries outside the standard library and for its folders.
- `jacket doc` no longer hangs on a shell block holding `$(`, `$?` or `$1`.
- `jacket dep add` reads `ssh://git@host/...` and `https://user@host/...` addresses whole.
- `jacket build` and `run` no longer take `-plug`, `-profile` or metaprogram arguments as `-p`.
- A test printing a stray start marker no longer crashes `jacket test`.
- `jacket test` no longer crashes on non-breaking or ideographic spaces in doc examples.
- `jacket test` no longer hangs on a golden argument whose variable holds its own name.
- `jacket test` finds tests in files that are not UTF-8 or cannot be read.
- `jacket test --path` with a path that does not exist is an error.
- `jacket dep remove` no longer reports success while leaving the entry in `jacket.toml`.
- `jailint`'s strict lifetime mode no longer reports `for items free(it);` as a double free.
- `use_after_free` reports a dynamic array's `data` read after its storage was freed.
- `manual_array_find` finds a loop that records the value found, as in `s = it`.
- `defer free(p); return p;` is reported once, not by `use_after_free` too.
- `unknown_allow` reports a `/* jailint: ... */` block comment, which is not read.
- `jailint` and `jailsp` report a path that is not UTF-8 instead of panicking.
- `jailint`'s lifetime rules do far less work on very long procedures.
- `jacket watch --help` prints the help and ends instead of watching.
- `jacket dep add` names an invalid member `jacket.toml` instead of saying the module is missing.
- `jacket doc` reads a module's `// test:` header from the documented library.
- `jacket test --accept` no longer passes a golden whose program a signal ended.
- A misspelled `stack-size`, `entry` or `gc-sections` key in `jacket.toml` gets a suggestion.
- A dependency with an invalid requirement of its own is an error instead of being ignored.
- `jacket migrate --apply` refuses to overwrite a file git ignores.
- `jacket test --accept` fails when it cannot rewrite a golden.
- `leaked_allocation` reports a `return`, `break` or `continue` that leaves memory unfreed.
- `jacket dep remove` keeps `jacket.toml` whole when the edit would not parse.
- `jacket dep` no longer deletes uncommitted edits, branches, stashes or another project's clone.
- A recipe whose source folder is outside its archive no longer moves that folder.
- `jacket test` runs the tests of both libraries when two share a folder name.
- A nested `jacket.toml` inherits the `[format]` settings of its workspace and the files above it.
- `jaifmt` never leaves a file half written, and `--stdin` fails when it cannot read or write.
- The Neovim plugin's `:Jai format` works on Neovim 0.11.
- `jacket test --coverage` no longer counts `@test` procedures or target-excluded imports as uncovered.
- `jacket bench` keeps the saved baseline when every benchmark failed.
- The language server reports every import of a missing module, not only the first.
- `jacket doc` drops links that would run code in the browser, such as `javascript:` ones.
- `jacket dep add lib@99` no longer leaves a `[resolver]` seed in `jacket.toml` when it finds no version.
- `jailint` is faster on programs that do not compile completely.
- Call hierarchy in editors shows calls added or removed since the program was last compiled whole.
- Completion offers a module for import even when another file has named it after `#scope_file`.

#### Examples

- `music` no longer shows freed lyrics for a track without any.
- Fixes in the `game2d`, `chip8`, `imageview`, `music`, `traceview`, `seek` and chat examples.
- The editor example asks before discarding unsaved changes or overwriting a file changed outside.
- The engine redraws shadow maps only when the light's view or what casts them changes.
- The engine no longer reads freed memory, shares or leaks arrays when duplicating and destroying entities.
- Adding or despawning with an `Entity` read from the engine's own tables no longer hits the wrong entity.
- Replicated engine components carry entity references and asset handles to clients correctly.
- Engine scenes save animation clips, skeletons and graphs by name, and warn once about each member they cannot save.
- The engine editor saves and duplicates the values from before a timeline preview, not the previewed ones.
- The engine editor no longer overwrites a settings file it cannot read or parse, and says why.
- The engine editor no longer crashes when a popup or a network error message closes.
- The engine no longer crashes after destroying a game that had loaded a hot library.
- The engine editor answers input promptly on a slow GPU, and on Windows it can rebuild scripts after a reload.
- The engine editor no longer freezes when VSync is off with no frame limit.
- Engine games play sound again after the audio device goes away and returns.
- Engine games exit with an error when they cannot open a window or find a graphics device.
- Moving the camera in an engine scene no longer makes its global illumination converge again.
- The kvdb example no longer loses records after a failed write, an unreadable log or a damaged record size.
- The sitegen example keeps `C#` headings and addresses with parentheses, and never reads its own output back.
- The engine editor asks before dropping unsaved changes, saves the scene from before Play, and keeps undo history correct.
- The editor example no longer discards later edits, overwrites files unasked or corrupts text through late language server answers.
- Engine: saving a scene or prefab keeps what prefab instances changed, and a failed save leaves the old file.
- Engine: bodies wake when what they rest on is removed, and collision end events come once.
- Engine: clients reconnect to a restarted server, and a lost packet no longer stalls the reliable channel.
- Engine: a malformed network packet no longer stops a server or client.
- Engine: copied and loaded `Networked` entities get their own id and reach the clients.

## [0.47.0] - 2026-12-19

Happy holidays!

### Highlights

- Experimental `-backend direct` builds take 2x fewer instructions than Cranelift and 3.5x fewer than LLVM `-O0`.
- The language server rechecks edits in projects with a build program over 100x cheaper and holds 1.5x less memory.
- VS Code debugs `#run` code, metaprograms and `#insert` text with breakpoints.
- `jacket build` and `jacket run` are incremental: a warm build of the editor example costs 51% fewer instructions.
- `examples/engine` is a 3D game engine and editor in Jai with hot reload, scripting, plugins, multiplayer and web builds.
- Compile-time code runs faster: programs that lean on `#run` cost 1.3x to 1.6x fewer instructions to check.
- `-os android` builds Android programs and `jacket build --target android` packages an APK.
- A Zed extension highlights Jai and starts `jailsp`.
- `Extensions/Font` shapes text with HarfBuzz, including ligatures, marks and right-to-left Hebrew and Arabic.

### Added

#### Language and compiler

- Compile-time code that reads or writes past a heap block, or into a freed one, stops with an error.
- `#asm SHA` blocks emit `sha256rnds2` and the other SHA instructions in LLVM and Cranelift builds.
- A name nothing declares is a member of the enum the context wants: `c: Cursor = ARROW;`.

#### Standard library

- `Extensions/UI` has signals, memos and effects: a change repaints only the nodes that read it.
- `Extensions/UI` has docking windows, overlays, tooltips, sliders, themes loaded from JSON and mouse cursor shapes.
- `Extensions/UI` can draw a window's title bar with `title_bar = .INTEGRATED`, and has `set_zoom`.
- UI text editing moves the caret and draws selections in right-to-left and mixed-direction lines.
- `Extensions/Font` holds the text stack from `Extensions/UI` and runs on WebAssembly.
- `Extensions/Font` shapes text in bidirectional order, and the engine's `Text` draws and wraps right-to-left paragraphs.
- `Extensions/Unicode` finds line break opportunities (UAX #14) and orders bidirectional text (UAX #9).
- `Extensions/File` has atomic writes, streams, sorted listings, glob, copy, move, links, locks, disk space, temp files and mapping.
- `Extensions/Digest` has MD5, SHA-1, SHA-2, CRCs, xxHash, XXH3, `hmac`, `hkdf`, `pbkdf2_hmac` and a constant-time `equal`.
- `Extensions/System` has environment variables, `run` with captured output, `random_bytes`, `open_library` and `process_id`.
- `Extensions/Text` has strict UTF-8, vectorized search, trim, split, join, replace, case and whole-number parsing.
- `Extensions/SIMD` has the arm64 and x86-64 SHA-1, SHA-256 and SHA-512 instructions as procedures.
- `Extensions/Protobuf` reads and writes the protobuf text format.
- `Extensions/Udp` sends and receives datagrams, and `Extensions/Desktop` lists monitors.
- `Extensions/Audio` plays through the browser, and `Extensions/WebSocket` runs in the browser.
- `Extensions/Pty` runs sessions on Windows through ConPTY.
- `Basic` has `U128` arithmetic, comparisons and shifts.
- `Http.download` saves a response body to a file, and `Archive.extract` keeps TAR permissions and runs on Windows.

#### Targets

- `-os android` builds for arm64 and x86-64 Android, and `jacket build --target android` writes an APK.
- `-backend direct` is our own unoptimized code generator for x86-64, arm64 and wasm.
- `jacket build --target web` builds a wasm32 program with its page; `--target web64` uses Memory64.
- `Input` reads keys, text and wheel from the page's canvas on wasm.
- FreeType works in wasm32 and wasm64 programs, and a wasm build links C libraries built for its memory width.

#### Tools and editors

- VS Code, `jaic -debug_compile_time` and `jacket watch --debug-meta` stop at breakpoints in `#run` code and metaprograms.
- `jaic -debug_compile_time=stdio` runs on Windows, so VS Code and `jacket watch --debug-meta` debug compile-time code there.
- Compile-time debugging names the text an `#insert` made, so breakpoints in it survive a rebuild.
- The language server puts *Show generated code* above each `#insert`, and VS Code shows it as a peek.
- In a trusted workspace a `#run` can run programs on every OS, so a `git rev-parse` shows the real revision.
- `jacket build` and `jacket run` rebuild only what changed, keeping units in `target/cache/units`; `jacket clean` removes them.
- `examples/engine` is a 3D game engine and editor in Jai with physics, audio, multiplayer, scripting, plugins and hot reload.
- A [Zed extension](docs/editors/zed-extension.md) highlights Jai with a Tree-sitter grammar and starts `jailsp`.
- `Bindings_Generator` turns header comments into Markdown doc comments ([bindings comments](docs/tools/bindings-comments.md)).
- The language server fades code that an unused-code lint marks and offers more quick fixes.
- `unconditional_recursion` denies a procedure that calls itself on every path.
- `jaic` reports unused code, takes `-W`, `-A` and `-D` for every rule and reads `[lint]` from `jacket.toml`.
- A `jacket.toml` takes the `[format]` and `[lint]` keys it leaves out from the files above it, in every tool.
- `jacket test` and `jacket bench` find `@test` and `@bench` procedures in any `.jai` file (#108, @sstadick).
- `Extensions/Testing` has `TESTING`, true when `jacket test` or `jacket bench` compiles (#108, @sstadick).
- The language server marks `@test` notes with a token modifier and explains them on hover (#108, @sstadick).

### Changed

#### Language and compiler

- Compile-time code runs faster: `#run`-heavy programs cost 1.3x to 1.6x fewer instructions to check.
- Warm checks replay stored library bodies: a small program costs 2.25x fewer instructions.
- Large builds peak 80 to 100 MiB lower on Linux.
- A top-level `#run`, `#assert` or `#code` waits for names a build program may still add with `add_build_string`.
- A constant index outside a fixed-size array is a compile error.
- Overload errors list how many overloads were tried and the closest candidates, with why each missed.

#### Standard library

- `free` on a `Json_Value`, `Toml_Document` or `Csv_Record` is removed; use `free_json`, `free_toml` or `free_csv`.
- `File_Ops`, `Directory_List`, `File_Map`, `Md5`, `Meow_Portable`, `Utf8`, `Byte_Search` and `Environment` are removed; use `Extensions/File`, `Digest`, `Text` and `System`.
- `Extensions/Hash_Map`'s `hash` returns `u64` (it was `u32`), as does `uuid_hash`, and strings hash with `xxh3`.
- `Frame_Arena`, `Stack_Allocator`, `Tlsf` and `Mimalloc` are one module, `Extensions/Allocators`; `fini` and `release` are now `free`.
- `Audio_Stream`, `Audio_Output` and `Audio_Device` are one module, `Extensions/Audio`.
- `Spatial`'s `deinit` is now `free`.
- `Extensions/Unicode_Text` is `Extensions/Unicode`, and its `Unicode_Text_*` types are `Unicode_*`.
- `Extensions/Time`'s `Zoned` is now `Zoned_Date_Time`, and `to_zoned` and `zoned` are `to_zoned_date_time` and `zoned_date_time`.
- `Extensions/UI` replaces `begin_frame`, `end_frame`, `key` and `state` with `mount`, `frame`, signals and handlers ([ui-reactive](docs/extensions/ui-reactive.md)).
- `Extensions/SDL3` is generated by `Bindings_Generator`, with SDL's documentation.

#### Tools and editors

- In projects with a build program, an edit costs the language server over 100x fewer instructions.
- The language server frees an indexed program's compile once its diagnostics are made, halving memory for many programs.
- Symbols in backtraces and debuggers are named `name.<hash>` instead of `name.12`.
- The editor no longer stops checks after a fixed time by default; `checkTimeLimit` opts in.
- Golden and compile-fail tests end with their expected output as `//= stdout`, `//= stderr` and `//= exit` sections.
- `jacket test --accept` rewrites those sections; the `.stdout`, `.stderr` and `.exit` files beside tests are no longer read.

### Fixed

#### Language and compiler

- `free_json` frees the block of a `*Json_Value` or `[] Json_Value` field. (#107, @ctzcs)
- A `0h` bit pattern has the type its digit count gives, `float16` to `float128`, and keeps its bits. (#109, @kragil)
- `Message_Phase.executable_name` ends in `.exe` on Windows, and `+Autorun` runs that file. (#106, @AregevDev)
- A build program's workspaces use the `-target` given on the command line.
- A dynamic library workspace writes `name.so` (`name.dylib` on macOS), and a later workspace links it by its `#library` name.
- A file saved twice within one clock tick is seen as changed, so builds no longer reuse old contents.
- A compile-time call to a procedure whose body never arrives stops with an error naming it, where it waited forever.
- `Context` is laid out by member name, so programs and libraries adding the same `#add_context` members agree on offsets.
- `in6addr_any` is one name when a program imports both `Socket` and `POSIX`, not an ambiguity.
- `jacket test` reports a type error in a test after a top-level `#if #exists(...)` instead of allocating without bound. (#110, @zhylmzr)

#### Standard library

- `Extensions/Linear` operators no longer crash `jaic` on Windows when an untyped literal is on the left.
- `Extensions/Time` reads a leap second (`23:59:60Z`) as the second before it and rejects 24-hour UTC offsets.
- `free_toml` leaves a `skip_deserializing` field alone, as `free_json` does.
- `Extensions/Deflate` reports a gzip header with a wrong byte as invalid, not as a stream cut short.
- A WebSocket server takes the first valid `permessage-deflate` offer when a client lists several.
- On Windows, `File` appends at the end after a seek, and keeps `\\?\` and UNC roots, so `\\?\C:\dir` opens.

#### Tools and editors

- Stopping a `jacket` command, even from Task Manager on Windows, stops the compiler and programs it started.
- The language server no longer reports errors for code a build program had not finished generating. (#105, @ctzcs)
- The language server finishes indexing projects whose build program adds code, such as the Focus editor.
- A build program whose compile-time code fails no longer makes the language server retry it forever.
- The language server no longer reports `exit` in a build script's `#run` as an error.
- A quick fix or refactoring edits only the text that changes, so undoing it keeps the cursor in place.
- VS Code debugging starts with no launch.json, and stepping over a call stops on the next line.
- `jacket test` names the signal or Windows exception when `jaic` crashes.
- The editor no longer fades code that is unreachable only on some targets, such as `if OS == .WINDOWS`.
- `Bindings_Generator` binds macros such as `SDLK_H` and `XK_H`, and the `static inline` functions of a header.

## [0.46.1] - 2026-12-14

### Highlights

- Build programs that handle typechecked messages no longer stall on large projects.
- `jacket migrate` on a whole repository is much faster and skips git-ignored files.
- `Io.connect` and `Http` connect over IPv6 and try every address of a host.
- A view `[] T` converts to a resizable array `[..] T`.

### Added

#### Language and compiler

Views are accepted where a resizable array is expected.

- A view `[] T` converts to a `[..] T`, which borrows its elements until it first grows.

#### Standard library

Connections use every address a name resolves to.

- `Io.connect` and `Http` try every address of a name, IPv6 included, and the first to connect wins (`Io.resolve_all`, `Io.connect_any`).

#### Tools and editors

More migrations for deprecated syntax.

- `jacket migrate` rewrites the deprecated prefix dereference `<<p` to `p.*`.

### Changed

#### Standard library

Each format module has its own release procedure.

- Decoded values are released with `free_json`, `free_toml`, `free_csv` and `free_protobuf`; `jacket migrate` rewrites `free(*value, Json_Decoded)`.

#### Tools and editors

Folder walks follow git, and named files are always used.

- A file named on the command line is migrated or linted even when `exclude` covers it.
- `jacket lint` and `jacket migrate` skip git-ignored files when walking a folder.

### Fixed

#### Language and compiler

Build programs no longer redo the same work on every name lookup.

- A waiting `#if` and a struct layout that failed on an undeclared name are no longer retried on every lookup.
- The build status line no longer disappears when compile-time code reads and writes files.

#### Standard library

Connections reach servers on any address family.

- `localhost` reaches a server listening only on `::1`, and a name whose first address is unreachable still connects.

#### Tools and editors

`jacket migrate` is faster and catches more renames.

- `jacket migrate` compiles only the programs a migration could change.
- `jacket migrate` renames a procedure that is used inside a macro body, such as `bubble_sort` in an `#expand` procedure.

## [0.46.0] - 2026-12-13

### Highlights

- `jailsp` compiles on worker threads, so inlay hints update 14 ms after a keystroke in a 150,000-line project.
- Linux x86-64 releases include the TPDE backend: a 60,000-line build takes 365 ms, 35% less than LLVM.
- Workspaces share settings and pins across member packages ([workspaces](docs/tools/dependencies.md#workspaces)).
- New directives: `#dynamic_specialize` and `$loc := #caller_location` defaults.
- `#deprecated`, `#place` and prefix `<<p` warn at each use and name the replacement.
- The bindings generator binds function-like macros, printf-style functions and named integer values as enums.
- `Extensions/Raylib` binds raylib 6.2 on macOS, Linux and Windows ([raylib](docs/extensions/raylib.md)).
- Extensions APIs follow one convention: `free` releases memory, `close` shuts down live resources ([guidelines](docs/maintainers/stdlib/api-guidelines.md)).
- `jailsp` asks on a project's first open which programs to check in the background. (#99, @zhylmzr)
- Hovers and `jacket doc` link citations to the cited code line or video time.
- Windows installs through Scoop: `scoop bucket add jacket https://github.com/matteopolak/scoop-bucket`. (#100, @Sorrow-Scarlet)

### Added

#### Language and compiler

- `-backend tpde` ships in Linux x86-64 releases: a 60,000-line build takes 365 ms, 35% less than LLVM.
- Unoptimized builds with `s128`, `u128` or x86 `#asm` use Cranelift instead of falling back to LLVM.
- `#dynamic_specialize` and `$loc := #caller_location` defaults are supported.
- A procedure type's parameter can default to `#caller_location`; a call can omit a defaulted parameter after a variadic one.
- `#deprecated` declarations, `#place` and prefix `<<p` warn at each use and name the replacement.
- `#deprecated` after a parameter's default warns where a call passes an argument for it.
- `#import("M")` and `#load("f")` accept the string in parentheses.
- `#import "math"` finds `Math` when no module has that exact spelling, so projects written on a case-insensitive filesystem build.
- An assignment can be the value of another, as in `end = p += 1;` or `-(a = b)`.
- `#this` at the top level of a file names the module, as in `This_Module :: #this;`.
- `using` a module inside a struct body makes its names visible to the struct, including with `,only(...)`.
- `return,macro_constant` parses in a macro, and `Code_Return.return_flags` reports `.MACRO_CONSTANT`.
- `ifx` works as a statement, and `S128` and `U128` multiply and shift.
- `get_build_options().import_path` lists the folders `#import` searches.
- Metaprograms see `#scope_bind` and `#scope_*` as `Code_Directive_Bind_Scope` and `Code_Directive_Get_Scope` nodes.
- `Code_Procedure_Call.overloads` lists every candidate header; `Code_Procedure_Header.polymorph_source_header` names an instance's origin.
- An `#import` whose arguments read a `#placeholder` waits for the build program to define it.
- An `#insert` of a name a metaprogram adds later waits for it instead of reporting an unknown identifier.

#### Standard library

- `Extensions/Raylib` binds raylib 6.2 on macOS, Linux and Windows ([raylib](docs/extensions/raylib.md)).
- `MacOS_Bundler` writes a custom `Info.plist` (`plist_start`, `plist_write_key_value`, `plist_end`), signs with `codesign` and packs a disk image with `create_dmg`.
- `Image`: `encode_image` replaces the per-format encoders, `read_image_info` reads every format, and `Decode_Options.format` forces a decoder.
- `Archive`: `read_archive` finds the format by default, `for` visits entries, and `find_entry` reads an entry by name or index.
- `FormatStruct.recursive_long_form_depth` applies a struct's print settings to the structs nested in it.
- `Thread` has `atomic_swap` and `atomic_read`, and `quick_sort` takes a caller-supplied value for the comparison.

#### Bindings

- The bindings generator binds function-like macros, printf-style functions, and C integer types with named values as enums.
- C enums are types in `SDL` and `POSIX`, so `.RESIZABLE` and `clockid_t.MONOTONIC` work ([native bindings](docs/maintainers/tools/native-bindings.md)).
- Vulkan flag types (`*FlagBits`) are generated from the headers.
- `Vulkan(VK_NO_PROTOTYPES)` leaves out the procedures; `d3d11` and `d3d12` add the debug layer only with `INCLUDE_DEBUG_BINDINGS`.

#### Tools and editors

- VS Code shows Run and Debug above a program's `main`, built through its build script or `jacket.toml` entry.
- *Add missing cases* and *Add missing fields* put the cursor on tab stops in clients with snippet edits.
- `[workspace] modules` names module roots: `jacket dep add repo#Extensions/Toml` finds nested modules, and `jailsp` never treats their files as programs.
- `jailsp` compiles on worker threads: in a 150,000-line project, inlay hints update 14 ms after a keystroke.
- `jailsp` completes `#import` parameters and asks on first open which programs to check in the background. (#99, @zhylmzr)
- `jailsp` shows a constant's type, as in `CUBE_SECONDS : float64 : 60.0`, and type hints inside polymorphic procedures.
- `jailsp` sends other open files' errors with a diagnostics pull, so Neovim and Helix see them change.
- `jailsp` completes `scope.` in macros with the names every call site declares, nearest first; hover and definition list each declaration.
- `jailsp` formats the block or statement a typed `}` or `;` finished, when `editor.formatOnType` is on.
- Workspaces share settings and pins across member packages ([workspaces](docs/tools/dependencies.md#workspaces)).
- Hovers and `jacket doc` link citations to the cited code line or video time.
- Windows installs through Scoop: `scoop bucket add jacket https://github.com/matteopolak/scoop-bucket`, then `scoop install jacket/jacket`. (#100, @Sorrow-Scarlet)
- `jacket test --exact 'A::t/a' 'A::t/b'` runs both subtests.
- VS Code dims the Jai code blocks inside comments (`jacket.comments.dimCode`) and shows compile errors before lints finish.
- The book's Build recipes chapter covers icons, app bundles, per-OS code, assets, native libraries and cross builds.

### Changed

#### Language and compiler

- `@deprecated` notes no longer mark deprecation; use `#deprecated`.
- `-backend tpde` compiles jaic IR directly; `-backend tpde-direct` and `Build_Backend.TPDE_DIRECT` are gone.
- `Code_Directive_Set_Scope` is the new name of `Code_Directive_Scope`.
- A module's own procedure hides a re-exported one with the same parameter types.
- `build_program` reads relative files from the folder of the build program that calls it.
- `alloc`, `NewArray` and `builder_to_string` take an `allocator` argument.

#### Standard library

Extensions APIs use `free` for memory, `close` for live resources, and errors that own nothing ([guidelines](docs/maintainers/stdlib/api-guidelines.md)).

- `Postgres`: `free` replaces the `free_*` names, `close` shuts down pools, listeners and pipelines, `parse_config` replaces `parse_url`.
- `Extensions/Json`: `free_json` is `free`, `json_get` is `get`, `Json_Maybe` is `Json_Field`.
- `Extensions/Toml`: `free_toml` is `free`, `toml_decode` is `from_toml`, `toml_get` is `get`.
- `Extensions/Csv`: `from_csv` and `to_csv` read and write documents, and `csv_next` is `next`.
- `Extensions/Protobuf`: `free_protobuf(*message)` replaces `free(*value)`, and `Error` is `Protobuf_Error`.
- `Http`: `get_text` and `get_json`, `free` for memory, `close` for responses and servers, typed `register_handler`.
- `WebSocket`: `read`, `write`, `close`, `free` and `parse` replace the `ws_` forms; options hold the client.
- `Web`: `free` replaces `deinit`, `Site_Writer` has `init`, `as_string` replaces `to_string`, `check_links` takes a `Link_Check`.
- `Hash_Map`: `free` replaces `deinit`, and `GROUP_SIZE` is private.
- `Deflate`: `inflate` and `deflate` take options and return `Deflate_Error`; `.MESSAGE` replaces the `_sync` forms.
- `Regex`: `compile` returns `Regex_Error`, `free` and `copy` replace `free_regex` and `clone`, and `replace` takes a limit.
- `Jai_Format`: `format_source` and `parse_config` return `Format_Error`; `find_config`, `is_ignored` and `apply_setting` lose the `format_` prefix.
- `Archive`: `free` replaces `free_archive`, `error_text` renders errors, and `Archive_Error` owns nothing.
- `Image`: decoders return `Image_Error` and take `Decode_Options`, and `free` replaces `deinit`.
- `UI`: `free` replaces the `free_*` names, `close` replaces `destroy_renderer`, and generic types get UI names such as `UI_Rect`.
- `Io`: `free` replaces `free_channel` and `free_line_reader`, `error_text` renders an `Io_Error`, and the scheduler's fiber types are private.

#### Bindings

- `GLsizei` is `s32` and still takes `u32` counts.
- `dirent.d_type` is an enum, so `d_type == .DIR` works ([native bindings](docs/maintainers/tools/native-bindings.md)).
- Fixed-size array parameters keep their length, so `pipe2` takes `*[2] s32`.
- `POSIX` no longer exports libm's `sin` and the like, which clashed with `Math`.

#### Tools and editors

- The Linux x86-64 archive needs glibc 2.39 (Ubuntu 24.04, Debian 13) or newer; the arm64 archive still needs 2.35.
- VS Code's *Run* lens and *Run File* build the program natively with `jacket run` and run it, instead of interpreting it.
- `jaic` and `jacket` commands print a header, rows and a verdict; `-timings` is gone ([jaic CLI](docs/tools/cli.md#output)).
- VS Code settings and commands are now `jacket.*`; the old `jai.*` settings still work but are deprecated.
- Hover shows a constant as `NAME : type : value`.
- VS Code opens standard library files read-only; `jacket.stdlib.readOnly` changes it. A stdlib inside an open folder stays editable.
- `jailsp` checks programs but not tests in the background by default, and checks each program once on open.
- A stdlib save in `jailsp` re-checks only programs that read it, and a revert to unchanged text re-checks nothing.

### Fixed

#### Language and compiler

- A debugger stopped inside a `#expand` macro shows the locals of the procedure that called it, as well as the macro's own.
- Every error code has a test, and errors point at the exact code and suggest a fix.
- Overload and argument errors list the candidates and name the wrong argument.
- Duplicate error codes were merged and unreachable ones removed, so `-A` and `-D` names of removed codes no longer exist.
- An import's arguments can read a `#run` that needs the `Context`, as in `#import "Basic"()(ENABLE_ASSERT = !RELEASE)`.
- `Operator_Type.POINTER_DEREFERENCE` is accepted as the older name of `PREFIX_DEREFERENCE`.
- A syntax node made with `New(Code_Directive_Insert)` or any other `Code_` type has its kind, so a modified body accepts it.
- A struct body sees the constants and parameters of a struct held in a `using` field.
- `RELEASE :: #run get_build_options()...` can be an argument of `#import "Basic"()(...)`; a true cycle is reported.
- `using M;` in a struct body finds a module the struct imports with `M :: #import "Math";`.
- `#add_context` accepts a pointer to a polymorphic struct whose `#modify` runs compile-time code.
- A by-value `for` variable is a copy, so growing the array inside the loop no longer changes it.
- `*Thing.{...}` builds a fresh value each time it runs instead of sharing one.
- Threads get an 8 MiB stack on every system, so deep recursion on a macOS worker thread no longer crashes.
- Big-endian targets store 16-byte integers, `float16` and `float128` in the target's byte order.
- `FLOAT32_NAN` and `FLOAT64_NAN` are quiet NaNs.
- A `#code` argument picks the `Code` overload, a braced literal the struct one, and a `Code` default runs when omitted.
- A note runs to whitespace but keeps bracketed groups whole, so `@note(a b)` is one note.
- A positional struct literal gives no value to a member written after `#place` or to a `void` member.
- A metaprogram reading `TYPECHECKED` messages no longer fails on a polymorphic struct's anonymous member.
- A `#run` of a procedure literal compiles in a cross build.
- Scope errors from `#insert,scope` and scope values point at the user's code.
- Reading `get_build_options()` after the build settings are applied no longer reads freed folders.
- A global that a macro adds with `add_build_string` from a procedure body is visible to the other procedures.
- Compile-time code in a Linux build made on macOS can call `sysconf`.
- A pointer to a struct with an `#as` pointer member passes where its base's pointer is expected.
- A constant, procedure or type declared in a procedure body can be used above its declaration.
- A metaprogram gets each body of the program's own sources once in `TYPECHECKED` messages before `TYPECHECKED_ALL_WE_CAN`.
- `#if #exists(name)` waits for a name a metaprogram adds, and is false only once no more code can arrive.
- The `Code_Push_Context` of `push_context,defer_pop` has the rest of its scope as its block.
- A procedure that uses a global another procedure adds with `add_build_string` no longer fails first.

#### Standard library

- `get_absolute_path` returns a path that does not exist yet instead of failing.
- Extracting an archive refuses an entry whose name ends in a slash.
- `find_visual_studio_in_a_ridiculous_garbage_way` uses a developer prompt's toolset when Visual Studio's install records are unreadable.
- `Windows_Utf8` has `wide_to_utf8_new`, which returns the converted string alone.
- `xxHash` has `native_XXH64`.

#### Bindings

- `BitBlt(..., .SRCCOPY)` and `CreateProcessA(..., .CREATE_NEW_CONSOLE)` compile.
- The Direct3D and DXGI modules use the `Windows` module's `BOOL`, and `d3d11` flag members are enums.
- `d3d11`, `d3d12` and `d3d_compiler` share their `d3dcommon.h` and shader reflection types, so values pass between them.

#### Tools and editors

- `jailsp` no longer leaks memory when an edit interrupts a check of a project whose `build.jai` creates workspaces. (#104, @Zebraine)
- `jailsp` offers a struct literal's unset fields after a comma typed before another value.
- `jailint` flags `x += 0;` and removes `x = x + 0;` whole instead of rewriting it to another no-op.
- Completion no longer offers a variable in its own initializer and lists the unassigned fields of an unclosed struct literal.
- `jailsp` shows indexing progress only after half a second of work, so an edit no longer flashes `indexing 0%`.
- On Windows, the background update check and the tools `jacket` and `jailsp` start no longer flash a console window. (#103, @zhylmzr)
- `jailsp` code lenses for polymorph instances and compile-time costs arrive on the first open instead of never.
- `jailsp` workspace symbols find procedures in the files of a program's local modules without opening them.
- `jailsp` lists a macro's `scope.` names first when the project folder is reached through a symbolic link.
- `jailsp` completes member names on a fresh open or after an edit, not an empty list.
- `jailsp` lists an enum's members for `.` on Ctrl+Space after the editor checked the text with the dot.
- The status bar stays busy, with a program count, until all background checks end, instead of flickering between programs.
- `jailsp` no longer checks a module's `build.jai` as a program, which showed unknown-identifier errors on its names.
- `jailsp` keeps semantic colors steady during a recheck, such as after moving a file's tab to a new window. (#98, @zhylmzr)
- `jailsp` lints finish under frequent diagnostics pulls.
- `jaifmt` writes keyword flags such as `cast,no_check` without spaces.
- The Neovim plugin indents as `jaifmt` does. (#102, @gamesh411)
- `jailsp` hover and go to definition on a `$T/interface I` or `$T/I` parameter use `I`, not its instances; completion on `$T/interface I` lists `I`'s members first, then those its instances add.
- VS Code turns off word-based suggestions for Jai, so completion after `.` lists only enum members from `jailsp`.
- VS Code highlights references faster in large files.

## [0.45.0] - 2026-12-07

### Highlights

- Every standard library API and [language reference](docs/spec) rule links the [public code or talk](docs/sources/README.md) it comes from.
- Macros take the caller's scope with `#scope_caller` and name others with `#scope_current`, `#scope_make` and `#scope_bind`.
- `return,invoker`, `defer,scope(s)` and `body_scope` replace backtick forms, which now warn; `jacket migrate` rewrites them.
- Built with `--features tpde`, `-backend tpde` writes unoptimized Linux programs with codegen twice as fast.
- `Windows`, `POSIX`, `GL`, `Vulkan`, `SDL`, `X11`, Android and the other bindings are generated from pinned headers.
- Compiles use less time and memory: standard library constants are parsed only when used.

### Breaking changes

| Was | Now |
| --- | --- |
| An untyped float constant nothing types is a `float64` | It is a `float32` unless it needs `float64` precision |
| A program's declaration clashing with an import's was an error | The program's own declaration wins |

### Fixes

- `*TABLE[i]`, `*CONSTANT.field` and `it` in `for * TABLE` point at the constant's storage, not a stack copy (focai on Zulip).
- Inlay hints on `for` loops read as `for value: T, index: s64: xs` and cover custom iterators. (#95, @Sorrow-Scarlet)

## [0.44.0] - 2026-12-02

### Highlights

- `Extensions/Linear` has vectors, matrices, quaternions, affine transforms and camera projections for games and graphics.
- `Extensions/Color` and `Extensions/Ease` add typed color spaces with perceptual mixing, and easing curves, tweens and springs.
- `Extensions/Geometry` and `Extensions/Spatial` add shapes, ray casts, overlaps, a uniform grid and a bounding volume tree.
- `Extensions/Noise` and `Extensions/Pack` add gradient, simplex and cellular noise, and half floats, packed colors and quaternions.
- Code under errors, warnings, notes and help is syntax-highlighted in `jaic`, `jailint` and the docs when colour is on.
- `jacket test` builds a root's doc examples and golden programs as shared programs; a stdlib run takes 46s, not 140s.

### Breaking changes

| Was | Now |
| --- | --- |
| `X :: -1; cast(u64) X` folds to `U64_MAX` | a compile error, as `cast(u64) -1` is; use `cast,no_check` |
| `Extensions/UI` `round` | `round_half_up` |
| `Extensions/Gltf` node transforms use `Math` types | they use `Extensions/Linear`'s `Mat4`, `Vec3` and `Quat` |
| a generated Protobuf message's `_unknown` field | `Proto.unknown_fields(*message)` |

### Fixes

#### Editors

- Emacs 29+ has a `jai-mode` package (`editors/emacs`) with highlighting, indentation and `imenu`; `M-x eglot` runs `jailsp`, as does lsp-mode.

#### Compiler

Clearer operator and polymorphic errors, and fewer allocations per compile.

- `// test: compile_fail("...")`, `warns` and `xfail` texts can hold `\"` and `\\`.
- An error in a polymorphic instance's body has a note at the call that made it, with the bound types.
- When no `operator` overload takes the operands, the error gives the reason each `#modify` turned them down.
- An error in the body of the `operator` overload chosen for the operands is reported, not "no `operator`".
- A struct constant's `#run` code sees the struct's fields in its `Type_Info`, which no longer stays empty afterwards.
- A decimal literal that `float32` holds exactly, such as `200000.125`, no longer warns that `float32` rounds it.
- Operators find the overloads declared beside their operands' types, so generic code works for any type that declares its operators.
- Programs compile with about 8–10% fewer allocations: standard library procedure bodies are parsed only when first used.
- Checking a program makes about 22% fewer allocations: lowering procedure bodies allocates about a third less.
- The first `#run` no longer clears the 32 MiB interpreter stack: large zeroed blocks get fresh pages from the system.
- A failed check on `cast(u64) 1 << n` says the cast covers the whole shift and suggests parentheses.
- When a `#modify` turns down every `operator` overload, the help no longer asks for an import the file already has.
- A call matching a procedure in each of two imported modules is ambiguous, not resolved by import order.
- A parameter typed `V.T` ranks as concrete, so it beats a generic overload taking `float`.
- With `operator *[]` declared, `m[3][0] = 5` and `m[3].x = 5` write through it instead of into a copy.
- A type such as `Trait(Thing, thing_get)` names its procedure arguments instead of showing internal numbers.
- Declarations named `s128`, `u128`, `float16` or `float128` compile again and hide the built-in type in their scope.

#### jailsp and jailint

One new lint rule.

- `jailint` rule `operator_from_type_module` (off by default) flags operators found only through their operand's type.

#### Standard library

Seven new game and graphics modules, and faster Utf8 and Protobuf.

- `@generate` generators that allocate no longer make the test report the generated array as leaked.
- `Extensions/Color` is new: typed sRGB, linear, Oklab, Oklch, HSV and HSL colors, hex codes, perceptual mixing and alpha compositing.
- `Extensions/Ease` is new: easing curves, CSS cubic-bezier and steps, tweens, frame-rate-independent damping and springs.
- `Extensions/Linear` is new: vectors, matrices, quaternions, affine transforms and camera projections for games, after Rust's glam.
- `Extensions/Linear` has scalar math (`sin`, `sqrt`, `abs`, `clamp`, `PI`, `TAU`), so game code needs no `Math` import.
- `Extensions/Linear` scalar math is `Math`'s and `Basic`'s own declarations, so importing both is not ambiguous; `abs(-3)` is a `float32`.
- `Extensions/Web` template holes accept `float32` and `float64` values; a literal such as `{1.25}` is a `float32` and no longer a compile error.
- `Extensions/Linear` adds `Quat` `normalize_or`, one-number `scale`, `recip`, `midpoint`, `move_towards`, integer `%` and `Mat / scalar`.
- `Extensions/Linear` `look_at_rh` and `look_at_lh` give a `Mat3` or `Quat`, and `look_to_rh` and `look_to_lh` take no eye then.
- `Extensions/Linear` adds `Mat3A` and `Affine3A`, the 16-aligned forms of `Mat3` and `Affine3`.
- `Extensions/Linear` `abs`, `min`, `max`, `clamp` and `sign` give integers integer results; `abs` of an unsigned integer is an error.
- `Extensions/Linear` adds scalar `mix` and `recip`, untyped literals in `Mat * .{...}` and `Quat * .{...}`, and frustum projections.
- `Extensions/Linear` adds `from_scaled_axis`, `rotate_towards`, vector `slerp`, `rem_euclid`, `div_euclid` and 2D `from_scale_angle_translation`.
- `Extensions/Color` adds `hex` constants, and `to_encoded_floats`, `to_linear_floats` and `from_encoded_floats` for clear colors and GPUs.
- `Math.TAU` is the `float32` nearest 2π, which is twice `PI`, not one step below it.
- `Extensions/Gltf` has `gltf_node_trs`, `gltf_unpack_vectors` and `gltf_unpack_matrices`.
- `Extensions/Geometry` is new: shapes, ray casts, overlaps with tolerance, closest points, frustum tests and light fitting, in 2D and 3D.
- `Extensions/Spatial` is new: a uniform grid and a bounding volume tree that takes inserts, deletes and moves.
- `Extensions/Noise` is new: gradient, simplex, value and cellular noise, fractal layers, domain warping, tiling and integer hashing.
- `Extensions/Noise` simplex noise has 1D, orientations and tiling to 4D; cellular noise reaches 4D and is exact at any jitter.
- `Extensions/Pack` is new: half floats, normalized integers, packed color words, octahedral vectors, 32-bit quaternions and a bit packer.
- `Extensions/Pack` `pack_r11g11b10f` clamps finite overflow to the largest value, as `EXT_packed_float` defines; infinity stays infinity.
- `Utf8.is_valid` checks short ASCII strings about 4x faster, and `Utf8.is_ascii` is new; Protobuf decodes strings faster.
- Protobuf sizes decoded repeated fields to their occurrences; decoding 2,000 tracing spans holds 2.0 MB, not 4.7 MB.
- Generated Protobuf messages carry one 8-byte pointer for unknown fields and storage, not 48 bytes.
- Time, Json, Regex, Meow_Portable, WebGPU and the MPEG decoder credit the projects they follow, and ship those licenses.
- Linear, Color, Ease and Noise credit glam, Oklab, Penner's equations and OpenSimplex2, and ship those licenses.
- A `..T` procedure with a defaulted parameter after it no longer clashes with a `[] T` overload.

#### Docs site

Wrapped code, steadier editors and a playground file tree.

- Code blocks, editable examples and the playground wrap long lines instead of scrolling sideways, with line numbers and underlines following.
- An edited doc example keeps its error underlines after showing more of the program around it.
- Doc editors keep inlay hints while you type, dropping only those on the lines you edit until the server answers.
- Extension pages are shorter, and comparison pages open with a features table and generated benchmark results.
- A Third-party material page lists each copied, translated or modelled item with its upstream, license and notice.
- The playground file list is a folder tree with New File, New Folder, rename, delete and a right-click menu.

#### Editors

A file icon fix.

- The VS Code `.jai` file icon has space around the J, matching the size of other file icons.

#### Repository tools

License files in every archive, and comparison pages that update themselves.

- `library_compare.py` and `http_compare.py` take `--update-docs`, which rewrites a page's results table between its markers.
- Release archives include `LICENSE`, `LICENSE-EXCEPTION`, `THIRD_PARTY.md` and the license texts of the Rust crates in the tools.
- The playground release includes the license, credits page and the wasm module's Rust crate licenses.
- Archives include the licenses of wgpu-native's Rust crates.
- The `.vsix` includes the licenses of its bundled npm packages.

## [0.43.0] - 2026-12-01

### Highlights

- The Learn book teaches what is specific to Jai by building one calculator, with chapters on macros and type info.
- `jailsp` answers every request after an edit inside a procedure body from the kept compile, with errors in milliseconds.
- `jacket` and `jailsp` tell you about a newer release from a cached background lookup; `JACKET_NO_UPDATE_CHECK=1` turns it off.
- `jailint` has a `compatibility` category, off by default, for code other compilers read differently.
- `s128`, `u128`, `float16` and `float128` are built-in types on every target, with soft-float where the machine has none.

### Breaking changes

- Compile-time code checks `s64`/`u64` casts like run time: `cast(u64) -1` fails; `cast,no_check` keeps the bits.
- `s128`, `u128`, `float128` and `float16` are keywords, so identifiers with those names no longer compile.
- Float16's `Float16` is the built-in `float16`, so `cast(u16) h` converts the value; `cast,force(u16) h` gives the bits.
- `Extensions/Long_Double` is removed: use `float128`, or `#jaic_type long_double` for C's `long double`. `jacket migrate` rewrites the import and names.

### Fixes

#### Compiler

Checking rules that were missing or wrong, and less work per check.

- A rejected overload's note names both types when a `.{...}` argument's member value has the wrong type.
- Checking a program whose sources never ask for typed code trees no longer records the type of every expression.
- A polymorphic parameter's default is checked against every instance, even when the call passes that parameter.
- A name `using` brings in twice is reported at its second declaration, with notes at the first and each `using`.
- A procedure type as a constant's value without `#type`, such as `F :: (s32) -> s32;`, is an error.
- UTF-8 decoding replaces each maximal ill-formed subpart with U+FFFD and reports `SOURCE_ILLEGAL`, as Rust and browsers do.
- An `ifx` with arms of one type keeps it under a wider target, so arithmetic on it wraps there.
- An integer variable compares with a float variable under the same conversion as arithmetic.
- Unary minus on an unsigned variable or constant is an error instead of wrapping.
- A struct-typed global names the struct's constant members, such as types, in a type position (`Sys.Window`).
- An argument that does not fit a polymorphic parameter such as `[] $T` is reported at the argument.
- A constant literal setting a string, `Type` or procedure over another union member's default no longer corrupts the pointer.
- `jaic` resolves each source file's real path from its folder's, so a check spends less time in path lookups.
- Unoptimized native builds write their DWARF in several compile units, built in parallel.
- `jaic -timings` names the functions the Cranelift backend took longest on (`jaic-slow-function:`).

#### jailsp and jailint

Faster startup, indexing and edits.

- `jailsp` lints after a body edit by solving again only the lifetime summaries of the edited procedures and their callers.
- `jailsp` keeps the lifetime summaries of procedures an edit only moved, instead of solving them again.
- `jailsp` no longer loses its place after an edit below a procedure body missing its `}`.
- `jailsp` reuses the lints of top-level statements an edit inside another procedure body cannot change.
- `jailsp` go to definition on a name bound by `half :: half_fast;` lands on that line, not on its target.
- `jailsp` completes and lists semantic tokens faster in large files: doc lookups no longer compare the file text.
- `jailsp` lexes and parses each document version once, and every request reads that one tree.
- `jailsp` starts faster: the stdlib's auto-import index is kept in the jaic cache until a stdlib file changes.
- `jailsp` resolves each path once, not on every request, which speeds up workspace symbols and indexing in large projects.
- `jailsp` scans a project's files on several threads when it indexes and searches workspace symbols.
- `jailsp` no longer re-checks programs that never read the file you are typing in, though they listed its folder.
- `jailsp` builds a program's lifetime summaries once per edit, not again for the workspace pass.
- `jailsp` asks the file system for a path's real location once per session, not once per check.
- `jailsp` merges the diagnostics of several programs in linear time, and `jailint` reuses the compiler's path lookups.
- `jailsp` publishes a check's diagnostics before freeing the compile the check replaced.
- `jailsp` opens a document with many syntax errors in linear time instead of quadratic.
- `jailsp` recovers from many unterminated strings in linear time; after one, later multiline strings show as unterminated.
- `jailsp` finds the doc comments and files of a module whose name has a dot, such as `Vec.2.jai`.
- `jailint` rules: `range_it_index`, `int_float_comparison`, `ifx_untyped_unsigned`, `float_literal_digits`, `constant_cast_range`, `constant_fold`, `variadic_type_recursion`, `pointer_overload_ambiguity`.
- `jailint` library: `lint_files` and `lint_each` take a `Pass`, whose `ProgramSummaries` passes over one compile share.
- `jailsp` colours variables declared in a body, including each name of `a, _, b := f()`, as variables, not parameters.

#### jacket and the standard library

- `jacket build` and `jacket run` show the toolchain and code generator, marking LLVM fallbacks; verbs are coloured by kind.
- `jacket migrate` rewrites old `ifx c a; else b`, `table_find` result order and `#place a;`.
- Windows builds of a dotted source such as `21.3_check.jai` get `.exe` and their own PDB (#92, @AregevDev).
- `Bindings_Generator` writes C function-pointer typedefs with `#type`, so the generated bindings compile.
- `Bindings_Generator` writes a C `float` literal in a macro, such as `1.5f`, as `cast(float32) 1.5`, so the constant stays `float32`.
- `load_zip_directory` reads entries that have a data descriptor (flag bit 3) instead of failing.
- `FD_ISSET` on Windows returns 0 for a null set instead of crashing.
- `Extensions/Json` programs compile faster: one cleanup per decoder and one procedure per variant type.

#### Docs site

- The playground's code scrolls with the editor again, instead of only the line numbers and the current-line bar.
- Tapping the playground editor or its options' fields on a phone no longer zooms the page in.
- On phones the playground header is one row, and it and the view bar hide while typing.
- The tool, extension, language and standard library pages are rewritten in plain sentences with descriptive headings.
- The docs colour every name in a declaration list like `a, b, c := f();`, not only the last.
- Doc editor popovers show messages with a `help:` line, and hovering any character of an underline shows its message.
- The docs colour the names an assignment writes to, as in `kind, _, next = next_token(...)`, as variables.
- Docs site links are pale cream in dark mode and muted brown in light mode, with fainter underlines.
- Inline code in a heading, such as `## \`defer\``, keeps the heading's size and colour on the code background.
- Learn pages end with plain text links to the previous and next page, without a box.
- Code hover popovers fade in and out, and close shortly after the pointer leaves, in the book and the playground.
- A console capture whose colours no longer match the command is stale, so the `Next` command shows plain again.
- Learn editors show the language server's colours, inlay hints and hover text on load, before any edit.
- Editing a Learn or guide example starts the language server, so errors, hovers, colours and inlay hints follow the edit.
- A site with a home page and no guides no longer shows an empty link in its header.
- On a phone the docs header keeps two rows, and a partial program's tools sit in its top bar.
- Learn chapters show the calculator where the text discusses it, as expandable ranges of the full program.

## [0.42.0] - 2026-11-30

### Highlights

- Build profiles: `--profile NAME` and `--release` on build, run, test and bench; `[profile.<name>]` overrides defaults; `--print-profile` explains them.
- `jaic -no_runtime_checks` turns off checks and stack traces as `-o` does, at any optimization level.
- Project builds, docs, coverage and baselines go into `target/`; `[output] max-size` (default 5 GiB) evicts least recently used entries.
- `jacket clean` empties `target/` (`--dry-run` prints sizes; `--kind`, `--all`, `--user-cache`); `jaic -intermediate_path DIR` places object files.
- [The book](docs/book/README.md) teaches Jai and Jacket in order; `jacket doc` builds such books from `[doc.book]`, with runnable examples.
- `Extensions/Build_Profile` applies profiles (`strip = true` too) and adds `build_program`, `copy_next_to_output` and OS-aware output names.

### Breaking changes

- The guides are now chapters of [the book](docs/book/README.md), served under `/learn`; the `/guides/*` pages are gone.
- `jacket test --profile NAME` also selects build profile NAME; a name matching neither table is an error naming the nearest.
- `jacket build` and `run` in a project write the executable to `target/out/<platform>/<profile>/`, not beside the source.
- `jacket doc` writes `target/out/doc`, coverage `target/out/coverage`, bench baselines `target/keep/bench-baselines`.
- `Extensions/Simple_Package_Free` is now `Extensions/Simple_Package`.
- jaic's flags and `-build_settings` form the build's settings, applied through `apply_build_profile`; created workspaces need it explicitly.
- Compile-time code always keeps runtime checks; `-o`, `-no_runtime_checks` and `.OFF` options remove them from written code only.
- `Default_Metaprogram` runs the Check plugin only with `+Check`; `-no_check` and `-no_check_bindings` are accepted and ignored.

### Fixes

#### Docs site, playground and editors

Example editors, highlighting and the playground in `jacket doc` sites.

- Doc editors show line numbers, error underlines and gutter icons at load, and hover types start the language server.
- Doc examples use floating icon buttons and a plain output pane; run errors are coloured and name `main.jai`.
- `jacket doc` and the playground colour procedure names, declared names and `@notes` in Jai code.
- The book, guide and playground editors draw a 2px caret, wider than a textarea's own.
- The playground runs a program without the checks its `.OFF` options turn off, as `jaic -run` does.
- Book editors tint the caret's line from where the code starts, not under the line-number column.
- The playground's caret keeps its full width at the start of a line.
- Error icons beside editor line numbers sit clear of the edge and of the numbers.
- The playground editor uses the book's code background.
- An example opened in the playground no longer shows unstyled first; a reload no longer flashes the default layout.

#### Compiler

Diagnostics, memory limits and front-end speed.

- Compile-time code asking for more memory than the machine has stops with exit 120 instead of swapping.
- A front end run through a metaprogram checks library declarations only once used, with 19% fewer allocations.
- A type mismatch between two same-named types points a note at each declaration, in calls, assignments, operands and casts.
- Diagnostics from `jaic`, `jailint` and `jailsp` show standard library files as `<stdlib>/...` instead of absolute paths.
- A chain of over a thousand operators, member accesses or calls is a nesting error, not a stack overflow.

#### jacket

Fixes in `jacket dep`, `test`, `bench` and the command-line output.

- `jacket test --check-only` for a second OS or part reuses the tests found earlier until a source changes.
- `jacket dep add` and `update` take `--min-release-age AGE` to waive the release-age policy for one entry.
- `[resolver] min-release-age = "0"` turns the release-age policy off even when `release-age-jitter` is set.
- `jacket dep add` and `init` write `[resolver] seed` before working out the jitter, so printed waits match later commands.
- `jacket dep update --to` refuses a version that is too new with the override note.
- `jacket dep update NAME --min-release-age AGE` records the key when the pin stays, up to date or held back.
- A first `jacket dep add` refused for a version's age keeps its seed, so later commands print the same wait.
- With `[project] entry` in a subfolder, dependencies in the project's `modules` are found by `jacket`, `jailint` and `jailsp`.
- `jacket dep list` with dedupe on names the shared copy each requirer uses and reports unmet requirements as errors.
- `jacket new`, `upgrade`, `migrate`, errors and warnings use coloured labels; `jacket bench` prints one aligned, coloured table.
- `jacket` writes `-build_settings` without braces, so macOS programs no longer print an AppKit property-list error.

#### Standard library

- `Json` reads documents nested to its default 256-level limit inside an `Extensions/Io` fiber without overflowing the stack.

#### jailsp, jaifmt and editors

Language-server, formatter and VS Code fixes, including linear-time handling of huge broken files.

- `jailsp` no longer fails outline, folding, highlighting, lens and link requests on an open `jacket.toml`.
- `jailsp` hovers break procedure signatures wider than 80 columns over several lines, one parameter per line.
- VS Code italicizes code in doc comment ```` ```jai ```` blocks; `jailsp` gives it a `documentation` modifier.
- `jaifmt` refuses code nested over 1000 brackets deep instead of crashing.
- `jailsp` no longer fails key completion in a `jacket.toml` after a non-ASCII character.
- `jailsp` semantic tokens for a document of tens of thousands of lines no longer take quadratic time.
- `jailsp` recovers from tens of thousands of unterminated statements in linear time, not quadratic.
- `jailsp` reports tens of thousands of syntax errors in linear time, not quadratic.
- `jailsp` finds the parenthesis closing each `(` once, so thousands of unclosed ones no longer take quadratic time.
- `jailsp` reports a bad `#char`, escape or number on the literal and keeps the declaration it initializes.

#### Repository tools

Fixes for contributors.

- The pre-commit hook no longer waits for a build slot while `git commit -- <paths>` holds the index lock.
- `tools/bench compare --linker PATH` links both compilers with one linker and records it in `summary.md`.

## [0.41.0] - 2026-11-29

### Highlights

- `jailint` reports top-level declarations that nothing reachable from the program's roots uses (`unreachable_declaration`, off by default).
- `Gltf` adds `gltf_world_matrices` (every node's world matrix) and `gltf_decompose` (a matrix into translation, rotation and scale).
- `jaic -completions bash|zsh|fish` and `jacket completions bash|zsh|fish` print shell completion scripts; `jacket completions SHELL --tool jaic` prints jaic's.
- `jailsp` checks, completes and describes `jacket.toml`, hints dependency releases, and holds back Jai diagnostics while it is broken.
- Debugger visualizers for LLDB, GDB and natvis show Jai strings, arrays, `Any`, enums and tables; `jacket debugger` prints the setup.
- Unoptimized Linux, macOS and x64 Windows (MSVC) builds use Cranelift: faster code generation, identical debug information (DWARF, or CodeView on Windows), and unwind tables on Linux and Windows. Optimized, MinGW and arm64 Windows builds use LLVM.

### Breaking changes

- `jaic` builds unoptimized programs for Linux, macOS and x64 Windows (MSVC) with Cranelift; `-backend llvm` keeps LLVM. Optimized builds still use LLVM, and `-backend` prints which ran.
- `Extensions/Time` follows jiff 1.0: `Zoned` is now `Zoned_Date_Time`, and `to_zoned` and `zoned` are `to_zoned_date_time` and `zoned_date_time`.
- `jacket dep` shares one copy per compatible version group by default; incompatible ranges no longer conflict.
- `jacket test` fails when a test-driver probe library is missing; `--allow-missing-prerequisites` skips those tests. `CI` no longer decides.
- `jacket fmt` starts `jaifmt` with the arguments as written; `jaifmt` reads `jacket.toml` and, with no path, formats the project.
- A project whose `[toolchain] version` differs from the running jacket is an error naming `jacket upgrade --version`.
- `jacket toolchain check` refuses an unknown target name and lists the known ones.
- `f(g())` passes only `g`'s first value; a multi-value result is no longer spread over several parameters.
- `jacket test` with no cache folder fails and says to set `JACKET_TEST_DEPS_DIR`.
- `jacket test` refuses a standard library folder without a prelude and says where the folder came from.
- `jaic`, `jailint` and `jailsp` no longer use the build machine's stdlib; set `JAIC_STDLIB` or keep `stdlib/` beside them.
- `jailsp` without a standard library exits with the error `jaic` gives, instead of starting without one.
- An unknown `jacket.toml` key is an error naming its line and the nearest known key, in every tool.
- `jacket.toml` keys are kebab-case (`max-nesting`) and `requires_jacket` is `jacket-version`; old spellings are unknown-key errors naming the new one.
- `[resolver] min-release-age` defaults to 2 weeks plus up to 3 days of jitter; `"0"` turns it off.
- A dependency's unreadable `jacket.toml` is an error naming the file; its `[project] import_path` is no longer read.
- A freestanding build without compiler builtins stops before linking; `jacket toolchain add TRIPLE` builds them.
- A set `JAIC_NATIVE_LIBS` that names a missing folder is an error.
- A set `LLVM_PREFIX` or `llvm-sys` prefix without `bin/` is an error, not a search elsewhere.
- An unwritable cache stops programs that need the crash runtime; set `JAIC_CACHE_DIR` to a writable folder.
- A `JAIC_REPORT_EXE` file that cannot be written fails the build.
- `-z stack-size=N` in linker arguments must be a number of bytes.
- A compile-fail test with no `.stderr` fails; `jacket test --create-missing` writes it. `CI` no longer decides.
- The cost-lens settings are `costLensSteps` and `cost_lens_steps`; `-profile_runs` and the lens count steps, not blocks.
- Naming a variable, constant or parameter `cast`, `xx`, `operator`, `context` or `size_of`, like other reserved words, is an error.
- Constructs `jaic` used to accept with a warning are errors (`operator-out-of-scope` and 21 more); `#target_features` and `note-with-spaces` stay warnings.
- `leniencies` is no longer a warning group for `-A`, `-W`, `-D` or `jacket.toml`.

### Fixes

#### Compiler

Language, diagnostics and `jaic` command-line fixes.

- An intercepted build no longer exports every declaration because the program imports a library naming `Message_Typechecked`; `jails` front end halves.
- A named `#import` inside a procedure body no longer leaves `context.io_scheduler` garbage in `jacket test` doc examples.
- On Windows, a build in a developer prompt without `VSCMD_ARG_TGT_ARCH` no longer starts `cl.exe` before linking.
- `-verbose` prints its tool lines (`Backend`, `Linker`) when stderr is a pipe or a log too.
- `build_native_libs.py --missing` rebuilds a shared native library built from other sources, such as by a worktree at another revision.
- `jacket test` no longer lets a stdlib library's siblings hide base modules: `#import "X"` in `Extensions/X` tests finds `stdlib/X`.
- Unoptimized Linux builds link when they use `ByteLookup`, and keep `Debug.backtrace` frames.
- CodeView type errors report the right type index, and builtin type lookups no longer allocate a record each.
- A `#scope_file` declaration may share a name with an import, and an unnamed `#library` inside a static `#if` is accepted.
- On x86-64, programs using the standard library's CPU feature checks build with Cranelift instead of falling back to LLVM.
- A foreign call into a `#library,system` that is not installed names the library and where it looked.
- Executables leave out procedures and variables only compile-time code uses: smaller files, faster `-O0` builds.
- `jaic -doc_gaps` follows every branch of an `#if OS` implementation import, so host-only aliases count as documented.
- The Jai lexer parses a `#string` here-string that `peek_token` reaches ahead of the next token, instead of asserting.
- `jaic -help` is in capitalised sections (`Usage:`, `Modes:`, `Exit status:`), bold when colour is on.
- `jaic -print_stdlib` fails when there is no standard library.
- An invalid `-target` is a command-line error, read once, so no step builds for the host instead.
- `jaic -interp` no longer stops a long-running program with "execution budget exhausted": `-run_budget` bounds compile-time runs only.
- `Module.operator *[]` parses as the name of that operator, like `Module.operator []`.
- A procedure only an unrun `#run` branch calls is type-checked, also in a program with no `main`.
- A parameter or multi-declaration named `case`, `if`, `for` or another statement keyword is an error.
- Declaring a name `ifx`, `then`, `else` or `using` is an error; backtick it to use the word.
- `jaic -target T app.jai +Plugin` compiles the plugins' metaprogram for the host and only the program for `T`.
- `jaic -check` sends no `PRE_WRITE_EXECUTABLE`, and a board plugin writes its linker script only for a build.
- A created workspace with no `main` fails with a clear error instead of a linker's `_main` undefined.
- `jaic` passes linker arguments and paths that are not UTF-8 through unchanged, and reports other such arguments instead of crashing.
- A failed `assert` in a test or doc example shows its line, not a crash and stack trace.
- A `main` with parameters, no body or a non-integer result is reported as such, not as never lowered.
- An unwritable cache folder, a missing `dsymutil` or a missing standard library each give an error with the next step.
- A compile-time `#if` case follows `#through;`, and takes `case;` only when nothing matches (#89, @ElectronPie).

#### Standard library and Extensions

Fixes in `Simp`, `GetRect`, `Http`, `Tls`, `Postgres`, `Toml` and other modules.

- Simp's `draw_prepared_text` and `generate_quads_for_prepared_text` apply small-caps and lining-figure effects.
- Simp's `get_font_at_size` no longer mixes up fonts that share a file name in different folders.
- `parse_plugin_arguments` honours `starting_index` when no plugin is given.
- `asn1_to_string` prints object identifiers in plain dotted form (`1.3.6`), without a trailing period.
- `accumulate_stream` returns true once a non-repeating stream has played past its end; it always returned false.
- `Sound_Player` pans a source straight above or below the listener to the center instead of producing NaN audio.
- `GetRect`'s open dropdown lists keep drawing after the first frame, and `z` orders overlapping ones.
- `GetRect` Tab keeps cycling completions, `append_text` never replaces a selection, and a wrapping color keyframe takes the wrapped color.
- `Elf_Endianness.MSB` in `executable_formats` is 2, the value big-endian ELF files carry.
- `Http`'s `release_tls_config` works from any thread: other schedulers close their pooled connections, and the setup is freed after.
- `Tls` adds `tls_config_detach` and `tls_detached_free`, which let a config's setup outlive the config.
- `Gltf` adds `gltf_remove_extensions`, which strips an extension from many objects in one pass over the document.
- `Testing`'s leak tracker caches which files are library code, which halves the cost of each tracked allocation.
- `Extensions/Simple_Package_Free` adds `free_package`, which frees a `Simple_Package` `Load_Package`'s entries, lookup and file bytes.
- `Image`'s JPEG decoder, `Postgres` internals, `Wasi_Runtime`'s thread scheduler, `Regex`'s engine and `Io`'s backend are no longer public.
- `Basic` parses its leak-report and memory-viewer code only with `MEMORY_DEBUGGER` on, which shortens every compile's front end.
- `Testing`'s tracking allocator answers capability queries without a name buffer and reports no heap, so `jacket test` no longer crashes.
- A ZIP written with ZIP64 records marks its classic end record, so readers find them. `Archive_Limits.zip64_from` lowers the ZIP64 cut-off.
- `Toml`'s `range=`, `message=`, `as_number` and `rename_all=` on a `Table(string, V)` field apply to its values.
- A typed `[..] Toml_Value` field reads `[[x]]` headers.
- Sound_Player on macOS counts only the unplayed part of a half-played buffer, so it refills on time.
- The C-backed `Default_Allocator` refuses a free or resize whose `old_size` exceeds the block, as the x64 heap does.
- Generated Windows C++ virtual slots that return a record keep the natural signature, without a hidden result parameter.
- `Bindings_Generator` refuses virtual slots that pass or return a record with a user-provided constructor.
- `Bindings_Generator` binds every listed source, including one that marks itself a system header, when given several.
- `Bindings_Generator` omits an `extern` variable of a record the headers never define, instead of failing generation.
- `JAI_IO_BACKEND` naming an unavailable or unknown backend stops the program with the reason, instead of falling back to epoll.
- `load_system_fonts` returns an error naming `JAI_UI_FONT` when no font is found, instead of adding blank fonts.
- `Extensions/Utf8` adds strict `decode`, `encode` and `is_valid`; Json, Regex, Postgres, Archive and UI use it; it replaces `Protobuf.valid_utf8`.
- `Regex` no longer exposes its engine internals, and `replace` with `$` groups no longer leaks per match.
- `Testing` runs a test's cleanups in the context the test started with, so an allocator the test installs never frees them.
- `Bindings_Generator` calls the caller's logger in the caller's context, not with the generator's temporary allocator.

#### jacket

Fixes in `jacket dep`, `test`, `doc`, `bench`, `migrate` and `upgrade`.

- `jacket dep add` and `update` note a newer version skipped by `min-release-age`, with its age.
- The pre-push check fails when the generated native bindings differ from `tools/binding_providers/generate.py` output.
- `jacket doc` resolves doc links from the files a module loads, as `jailint` and the editor do.
- `jacket bench` colours its report like `jacket test`: bold names, a highlighted estimate, green, red or dim `change:`. `NO_COLOR` applies.
- `jacket toolchain add` and `jaic`'s progress lines, `JAIC_PROGRESS=plain` included, follow the diagnostics' colour rule, so `FORCE_COLOR` colours them.
- `jacket migrate` drops a migration that would add errors and applies the rest; it skips non-UTF-8 files.
- `jacket migrate` rewrites `f(allocator = a)` to `f(,, allocator = a)`.
- `skip_on(.CHECK)` skips a test under `jacket test --check-only`, for a `#run` that builds and runs a program.
- `jacket bench` writes paths relative to the project in baselines and JSON, and prints the saved baseline's relative path.
- A missing `git`, `curl`, `tar`, `python3`, `node`, `jaifmt`, `jailint` or runner stops the command first and names the install command.
- `jacket test --check-only` type-checks tests, not only doc examples, for another OS.
- `jacket test --partition time:K/N` splits tests into parts of equal recorded time.
- `jacket doc -- -os X` no longer changes the check of which modules build for wasm.
- `jacket test` deletes dependency-store entries unused for 30 days.
- A compile-fail `.stderr` writes files under an `-import_dir` as `$IMPORT1/...`, not as absolute paths.
- `jacket dep` checks for `git`, and `curl` when an age policy applies, before changing anything, and names the install command.
- A project outside a git repository, an unreachable remote and a refused login each say what to do.
- `jacket dep add`, `update` and `remove` undo their changes on failure, and `update` changes nothing unless all resolve.
- `jacket dep add --name` removes a vendored copy only after the remote and age policy pass.
- `jacket dep` works from a git hook, never waits for an SSH prompt and reads non-ASCII submodule paths.
- A relative local repository path given to `jacket dep add` is made absolute once.
- A dependency whose `path` leaves the project, or that sets two of `version`, `tag`, `rev`, is refused.
- `jacket test` and `jacket doc` read a relative `JAIC_STDLIB` from the working directory and hand every `jaic` the absolute path.
- `jacket test --coverage` writes its report below the checkout for a relative `JACKET_OUTPUT_DIR`, not the working directory.
- A test-driver probe that does not build shows the failed `cc` or `ar` command and its output.
- `jacket run` and `jacket test` fail when `jaic` reports no executable, instead of guessing its path.
- `jacket doc` reports a wasm check it could not start instead of treating it as unsupported.
- `jacket test --changed` reports a compiler it could not start instead of running every test.
- `jacket upgrade` rejects a release answer without an asset list.
- `jacket migrate` reports a file it cannot read instead of skipping it.
- A doc example that times out stops every process it started.
- Golden-file diffs of long outputs show the changed lines.
- `jacket test --coverage` finds `llvm-dwarfdump` where the other LLVM tools are found.
- Doc and test HTML replace control characters instead of writing invalid XML.
- `jacket upgrade --version 0.22` means `v0.22.0`.
- `jacket doc` checks and reads modules on every core.
- `jacket test` type-checks roots in parallel, and `--partition` splits that checking between the parts.

#### jailint, jailsp, jaifmt and editors

Lint rules, language-server behaviour, formatter configuration and editor support.

- `jailint` on a lone file lints a module's shared part outside its folder as the module that loads it.
- `jailint`'s `broken_doc_link` accepts links to declarations in another target's `#if` branch, as `jacket doc` does.
- `jailint` reads the members used after a release from the program's events, not its source text.
- `jailint` keeps a value a body stored in caller memory across calls that write no memory.
- `jailint` reports a pointer used after a call freed and replaced its field (`free(h.p); h.p = New(int)`).
- `jailint` and `jailsp` finish a failing module import in seconds and stop its audit at the time limit.
- An error inside an `ifx` branch is reported by `jailint` and `jacket migrate`, not hidden by editor recovery.
- `jailint` treats a failed fatal cast, variadic-size or atomic-alignment check as the end of its path.
- `jailint` treats a freed field as usable again only when the call overwrites it on every path.
- `union_read` no longer counts `v.kind == .X` as a check for a member other than the one `X` names.
- `jailint` and `jailsp` resolve a library's own name from its `tests` folder, as `jacket test` does.
- The `float32` literal warning also covers typed constants, and `jailint --fix` writes the `float32` spelling (replaces `lossy_float_literal`).
- `jailint` lifetime rules scale linearly with procedure size, and `jailsp` keeps finished files when indexing is interrupted (#88, @ctzcs).
- `jailint` runs have no wall-clock check limit unless asked, so the diagnostics do not vary with machine load.
- `jaifmt` and `parse_config` reject an unknown `[format]` key like the Rust tools; `unknown_keys` and `format_unknown_setting_note` are removed.
- Go to definition and related notes open generated code (`add_build_string`) as read-only `jai-generated:` documents.
- Go to definition on a note finds a reader that only a skipped library body's generic instance has.
- `jailsp` runs compile-time services with the `jaic` beside its real path, through symlinks.
- `jailsp` keeps showing lints, moved with the text, while it checks an edit, instead of clearing them.
- `jailsp` lints the open files of a program in one pass, building its lifetime summaries once.
- `jailsp` workspace symbols find names gained on disk and are placed right in files too deeply nested to parse.
- `jailsp` keeps hover and highlighting between two separate edits made since the last check.
- `jailsp` analyses test files as programs of their own and no longer notes them `not-in-program` (#87, @zhylmzr).
- Renaming a global in `jailsp` also renames the `using` line that names it.
- The editor grammars, Neovim plugin, `argdef` crates and `rust-spacing` are now MIT OR Apache-2.0.
- The VS Code extension debugs a Jai file under CodeLLDB; the Neovim README has an nvim-dap setup.
- VS Code's fix-all for `jailint` findings works when no compile of the file is cached.
- `jailint`'s `broken_doc_link` accepts links to what `Windows`, `POSIX`, `Objective_C` and `Curl` re-export for another target.
- An extension's doc link may name a declaration of the base module it builds on, found through its imports.

#### Windows, macOS and Android

Platform-specific fixes.

- The Windows `toggle_fullscreen` names its first result `success`.
- `reader_create_channel` on Windows logs the call that failed, as it does on Unix.
- On Windows, a `#program_export` whose name is not ASCII links with link.exe and lld-link.
- Windows crash stacks keep procedure names outside the ANSI code page, such as `unicode_fault_─_é`.
- Windows consoles show UTF-8 such as `─` in any code page; pipes and files get the exact bytes (#91, @AregevDev).
- Compile-time `mmap`, `mprotect` and `munmap` work when the compiler runs on Windows.
- Compile-time code finds its files when the compiler runs from a Windows network share (`\\server\share`).
- On Windows, jacket errors when `SystemRoot` is unset instead of assuming `C:\Windows`.
- On macOS a failed `ld` link reports `ld`'s error, with no retry through `cc`; `SDKROOT` and `MACOSX_DEPLOYMENT_TARGET` apply.
- On a Mac, `jaic` takes libclang only from the selected developer folder, and says how to select another when missing.
- The Android zip writer's `.DEFLATE` entries are compressed; they were stored uncompressed.
- `apk_verify` fails on any signature, digest or certificate mismatch, checks every signer, and validates the certificate.
- Android's handmade build mode signs its APK with the module's own signer; it loads OpenSSL 3's libcrypto at run time.
- Android keystore passwords reach `keytool` and `apksigner` through the environment, not their command lines.
- `Android/Toolchain` loads its build and loader procedures: `android_generate_apk` with options, `Android_Build_Options` and the loader app.
- A named `#import "Android/Toolchain"` no longer reaches the module's file-local helpers.
- On Windows, a fiber that overflows its stack prints which fiber and exits 139, instead of crashing silently.
- The nix package links through the store's `cc` on macOS, so it builds without Xcode.

#### Cross and bare-metal targets

Fixes for compile-time code, runners and linking on other targets.

- On 32- and 16-bit targets, interpreted pointer arithmetic and integer-to-pointer casts wrap at the pointer width; faults name program addresses.
- A cross build runs a top-level `#insert #run` once, on the host, and reports its error once.
- Compile-time code for Linux on macOS, or the reverse, gets `stat`, `open`, `readdir` and `errno` in the target's ABI.
- Compile-time code for Linux on macOS, or the reverse, fails clearly on other calls the two C libraries make differently.
- Compile-time code for Windows on Linux or macOS refuses C runtime calls that differ from the host's, such as `fopen`.
- The sandbox gives macOS programs Darwin's `open` flags and error numbers.
- A freestanding link with a trailing `-T` reports the missing linker script instead of failing inside `ld.lld`.
- `jacket run` and `jacket test` with `--target TRIPLE` for another machine ask for a runner instead of using the host.
- Compile-time code for 32-bit targets stores a pointer in a local without overwriting the next member.
- Atomic operations in compile-time code for s390x and powerpc64 use the program's byte order.
- `stat`, `lstat` and `fstat` fill the right record on armv7 Linux and work at compile time on s390x and powerpc64.
- Compile-time C library calls on 32-bit and big-endian targets fill `stat`, `tm`, `timespec` and end pointers at the program's layout.
- On 32-bit targets the runtime and `Wasi_Runtime` pass `size_t` at C's width, so linked C code sees the right sizes.
- Threads in wasm32 programs no longer trap: the green-thread runtime finds its control record's pointers at 4 bytes.
- Integers cast to procedures or pointers at compile time, like `SIG_ERR`, keep their values on 32-bit targets.
- `GetCommandLineW` in compile-time code for 32-bit Windows programs returns an address in the program's memory.
- `jacket test --target BOARD` reports golden tests and running doc examples as skipped, and runs compile-fail tests.

## [0.40.0] - 2026-11-24

### Highlights

- `jacket dep` manages git dependencies as pinned submodules, with version ranges and a release-age policy ([docs](docs/tools/dependencies.md)).
- Cross and bare-metal builds find their linker, sysroot and builtins on their own and print where each came from.
- `jacket toolchain add` fetches a pinned Linux sysroot or builds compiler-rt builtins; it is the only command that downloads.
- The docs site has a playground with compile options, hover information and go to definition.
- New allocators for `context.allocator` in `Extensions`: `Mimalloc`, `Tlsf`, `Frame_Arena` and `Stack_Allocator` ([docs](docs/extensions/allocators.md)).
- `jaic`, `jailsp` and `jailint` build for 32-bit hosts such as `i686-unknown-linux-gnu`.

### Breaking changes

- `jacket targets` is now `jacket toolchain`, which also checks that each target's tools are installed.
- Removed `JAIC_LLD`, `JAIC_WASM_LD`, `JAIC_SANITIZER_CC`, `JAIC_CROSS_LIBS` and `JAIC_REQUIRE_TOOLCHAIN`; use `-linker`.
- `tools/embedded/build-compiler-rt.sh` is gone: run `jacket toolchain add TRIPLE`.
- `Bindings_Generator` passes one target triple to clang on every OS, so `i686-linux-gnu` and `avr` lay out correctly.
- `jacket doc --runtime` needs the whole browser bundle and fails with the build command when a file is missing.

## [0.39.0] - 2026-11-24

### Highlights

- `jailsp` publishes errors after a keystroke in about 330 ms instead of 730 ms; the first completion takes 18 ms.
- `jailsp` skips checking stdlib procedure bodies until compile-time code or the lints need them.
- The interpreter plans each foreign procedure's calls once; a call-heavy benchmark takes 1.95 s instead of 3.34 s.
- `jailint` shares parsed files across the roots of a run and no longer contends on the system allocator.
- `jaifmt` formats files in parallel (`-j N` sets the workers); checking this repository takes a third as long.
- Go to definition on a note lists the code that read it; `unused_note` (off by default) reports unread notes.

### Breaking changes

- `Byte_Search.find_any` and `find_last_any` take the bytes as an array: `find_any(text, .[#char ",", #char "|"])`.

### Fixes

- On Windows, `jailsp` gives freed memory back to the system after each compile. (#85, @ctzcs)
- `jailsp` publishes compiler errors as soon as the check finishes, and the lint findings after them.
- The first completion in a busy `jailsp` session no longer waits for the auto-import index.
- Member completion works after a space before the dot (`value .field`).
- Completion after a cast's type offers the enum's members: `cast(Dir) .` lists `.WEST` and the rest.
- Hover on a `#bake_arguments` procedure's parameter shows the parameter, not the baked value.
- Renaming a parameter also renames named arguments in calls through procedure values and variadic packs.
- `jailsp` counts compiles for other targets toward its kept-compile limit and no longer keeps old named arguments. (#85, @ctzcs)
- On Windows, `#cpp_method` struct results go through a pointer after `this`, as MSVC expects, fixing D3D12 handles. (#86, @jthinkthereforejam)
- `using` a global works when its struct's fields come from `#if` or `#insert`.
- A procedure nothing calls can use a name that another uncalled procedure declares with `#insert,scope`.
- A type mismatch between two module instances names each one, e.g. `*Generator in Bindings_Generator(TARGET_OS = .LINUX)`.
- `jacket test --changed` reuses the file lists earlier test compiles recorded, and builds missing ones in parallel.
- Compile-fail `.stderr` files write project paths as `$ROOT/...`, so they match across machines ([testing](docs/tools/jacket-test.md)).
- Doc pages render `<kbd>` keys instead of showing the tags as text.

## [0.38.0] - 2026-11-22

### Highlights

- New targets: WebAssembly (`wasm32-wasi`), i686, ARMv7, s390x and PowerPC64 Linux; `ARCHITECTURE` tells them apart ([targets](docs/book/other-targets.md)).
- Bare-metal AArch64, Cortex-M and AVR (Arduino Uno): `OS == .NONE`, volatile accesses, interrupt and section notes ([embedded](docs/targets/embedded.md)).
- `jacket build|run|test --target NAME` builds and runs on a target, board or `[target.NAME]` table; `jacket targets` lists them.
- New lint rules, off by default: `freestanding` and `narrow_pointers`.
- A new guide: [other targets](docs/book/other-targets.md), from WebAssembly to the Arduino Uno.
- `jacket doc` renders GitHub alerts, and runs guides' `console` blocks, failing on drift and showing their colours.

### Breaking changes

| Was | Now |
| --- | --- |
| `Ty::size()`, `layout::POINTER_SIZE` | take the target's `DataLayout` |
| `for 0..b.iterations - 1` and `reset_timer(b)` in a `@bench` | `for b`; `pause_timer(b)` leaves work out of the time |
| `init_runtime()` set `context_info` | call `describe_context()` when you need it |

### Fixes

- Sound_Player no longer crackles on Windows. (#84, @spytheman)
- On Windows, OpenGL windows no longer abort with "WGL context selection failed". (#83, @spytheman)
- Hover shows every parameter of a multi-line declaration. (#82, @ElectronPie)
- `malloc` and `memmove` work on 32-bit ARM.
- `for x` says no `for_expansion` is visible for its type, instead of a mismatch against another type's.
- `jacket test` colours its report under `FORCE_COLOR`, and shows nearby paths relative, as jaic does.
- `jacket migrate` also renames `Swap`, `get_time`, `bubble_sort` and `.COMPILATION_PHASE`, and fixes `#assert(..., message = ...)` and `follow_symlinks`.
- `jacket migrate` rewrites `make_vector2` calls whose arguments start with `cast` or `xx`, and keeps arguments after `allocator =` ordinary.
- `set_optimization(.OPTIMIZED_SMALL)` and `.OPTIMIZED_VERY_SMALL` no longer stop the build with "The optimization level \"Os\" is no longer supported".
- A board hello program is far smaller: `print("text")` skips the formatter, and `init_runtime` skips `Context` type information.
- A call with no extra arguments picks an overload taking constants (`$text: string`) over one that packs a variadic.

## [0.37.0] - 2026-11-21

### Highlights

- `jacket migrate` rewrites code for an older Jai to the current language. It prints a diff, and `--apply` writes it, but only to files git can restore. It renames `Context` to `#Context` and `#foreign_library` to `#library`, rewrites `make_vector2(x, y)` as `Vector2.{x, y}` and `New(T, allocator = a)` as `New(T,, allocator = a)`, drops versions from imports such as `freetype-2.12.1`, and points removed procedures like `get_time` to their replacements.

### Fixes

- GetRect no longer crashes on the first label when no font is set. Text uses a bundled Noto Sans sized to the widget. (#80, @max3a3)
- A backtick on one loop name inside a `for_expansion` now declares only that name in the caller: ``for c, `it_index: text`` gives the body `it_index`, and ``for `it, i: xs`` no longer leaks `i`. (#79, @max3a3)

## [0.36.1] - 2026-11-18

A false double free in `jacket lint` is gone, and calls may put a trailing comma before `,,`.

### Fixed

- `jacket lint` no longer reports a double free when a wrapper calls `free_json` (or another procedure with a body and a `@FreesArgument` note) and the caller then frees the value: the linter reads that note only on a declaration without a body, as documented, and `free_json` no longer carries it. (#76, @ctzcs)
- A call may end its ordinary arguments with a trailing comma before `,,`: `f(a, b, ,, allocator = temp)`.
- `jacket lint` reports a double free when a foreign release noted `@FreesArgument` takes a pointer to a struct (`freeaddrinfo(info)`) and the pointer is freed again; it took such a release to free only what the struct owns.
- `jacket fmt` writes a trailing comma before `,,` apart from it, `f(a, b, ,, allocator = temp)`, instead of running the three together.

## [0.36.0] - 2026-11-16

`jacket lint` reports the compiler's warnings alongside its own findings.

### Breaking changes

| Was | Now |
|---|---|
| `jacket lint -D warnings` passed on a file with compiler warnings | It fails on them, as `jacket check -D warnings` does; allow them by code, `leniencies` or `compiler` in `[lint.rules]`, `[[lint.overrides]]` or `-A` |

### New

- `jacket lint` reports the compiler's warnings in the files it lints, as `jacket check` does, with the compiler's suggestions (`--fix` applies the safe ones). `-A`, `-W`, `-D`, `[lint.rules]` and `[[lint.overrides]]` take their codes, `leniencies` or `compiler` (all of them). (#74, @zhylmzr)

### Fixed

- The message for a bench with a bad `@samples(...)` or `@min_time(...)` note shows the example, `@samples(100)`, that it left out.

## [0.35.3] - 2026-11-15

### Changed

- The standard library is also licensed under MIT OR Apache-2.0, so modules can be copied into other projects.

### Fixed

- An error a metaprogram reports with `compiler_report` at a location in a file this compile never loaded (a file of a workspace it created, or an input such as a `.proto` schema) now points at that location, not at the `compiler_report` call, and the underline leaves out a comment at the end of the line. (#70, #71, @karriszou)
- A build file with no `main` that creates its own workspace is told to add `set_build_options_dc(.{do_output = false});`. (#73, @karriszou)
- `Shared_Memory_Channel.reader_create_channel` logs which system call refused to create the channel, and its `errno`, on Linux and macOS.
- `#asm` SSE4.2 string compares (`pcmpistri` and the rest) compile to one shared helper per control byte instead of an expansion at each use, so a function with many of them no longer takes minutes to build at `-O2` on Apple silicon; they also run faster in the interpreter.
- `jailint --fix` and the language server's fix-all no longer delete a statement that is the whole body of a `for`, `if`, `while` or `defer` written without braces, which left the file unparsable; the `;` stays as an empty body.
- The lifetime lints follow values passed in aggregate parameters again (broken in 0.35.1).
- Hovers in the language server keep working after a check that took longer than the check time limit.
- The language server's hover cuts a long declaration at the same point however it is laid out.
- On Linux, compile-time code that aborts no longer leaves the compiler waiting on a core dump handler.

## [0.35.2] - 2026-11-12

`print` keeps working in programs without a console.

### Fixed

- `print` no longer stops a program that has no standard output, such as a Windows program linked with `/SUBSYSTEM:WINDOWS`; the text is dropped. (#68, @zhylmzr)

## [0.35.1] - 2026-11-11

Fixes to calls through procedure values, `using` parameters in `#run` and aggregate parameters.

### Fixed

- A call through a procedure value (`callback := report; callback(3, "%", "ERR")`) packs variadic arguments, as a direct call does. (#66, @max3a3)
- A `#run` inside a procedure can read the struct parameters of a `using` parameter (`for value_types` in `Tagged_Union` code). (#67, @max3a3)
- An aggregate parameter is read in place, so a pointer into it (`cast(*T) u.bytes.data`) stays valid after the call. Only `*p` of the whole parameter makes a copy.

## [0.35.0] - 2026-11-10

Faster leak reports, Csv, Json trees and language server, plus fixes to here-strings, `#run` constants and overloads.

### Breaking changes

| Was | Now |
|---|---|
| Text after a `#string` terminator name on its line was dropped | An error (`lex-text-after-string-terminator`) |
| `x: u64 = #run cast(s64) 16` compiled | An error, as for a typed constant |

### Improved

- Memory-debugger leak reports no longer take quadratic time with many allocations, allocation sites, ownership links or `this_allocation_is_not_a_leak` marks.
- `Extensions/Csv`: typed rows decode numbers straight from the field bytes (about 10% faster); long records from a chunked source read about 1.8x faster, and the window shrinks back afterwards.
- `Extensions/Json`: `to_json_value` allocates no frame stack for documents up to 16 levels deep.
- `Memory.copy` runs at `memcpy` speed.
- `jailsp`: a build metaprogram compiles once for polymorph code lenses, and the first auto-import completion reads each stdlib file once.
- `jailint`'s `union_read` help names the shared first field (`e.type`) as the tag.

### Fixed

- A `#string` terminator name may follow on a later line, after blank lines or comments. `Jai_Lexer`, `jaifmt`, `Extensions/String_Literal` and the VS Code and Neovim grammars read these headers too. (#62, @max3a3)
- `jaifmt` drops trailing blanks on a here-string's header line.
- An integer computed by `#run` is untyped, like a literal, so `u64_value * SIZE` compiles when `SIZE :: #run size()` returns `s64`. (#63, @max3a3)
- Arithmetic on an untyped struct literal picks the overload whose parameter can hold the literal: `scale(m, .{1, 1, 1} * f(2.0))` takes the `Vector3` one. (#65, @max3a3)
- `Extensions/SDL3` loads on Windows: `#library,no_dll` libraries are no longer loaded by compile-time code. (#64, @max3a3)
- The memory debugger records `Pool` and `Flat_Pool` blocks, so leak reports show pools that were never released.
- `Extensions/Postgres` typed queries count `..values` of a fixed `[N] Any` as N arguments.
- `jailint` warns (`lint-test-note`) about a `// test:` note that does not parse, including in `#load`ed files.
- `jacket test --coverage` leaves out `benches` folders.
- On Windows, interpreted programs read the `GetLastError` their last foreign call left, whatever the interpreter did in between.
- Compile-time code that targets Windows can reserve memory (`Flat_Pool`, `VirtualAlloc`, `VirtualProtect`, `VirtualFree`, `GetSystemInfo`) in `jailint` and the language server.
- `jaic -interp -os wasm` on Windows finds files by their full `C:/...` paths, so paths built from `#filepath` work.
- `jailint` on a folder leaves out `tests/compile_fail/` fixtures, as `jacket test` does.

## [0.34.0] - 2026-11-09

### New

- `Extensions/Csv`: streaming CSV reader and writer with typed rows from structs (`@csv(name=...)`), limits and error positions.
- `Extensions/Time`: dates, clock times and instants, IANA time zones with DST handling, calendar spans, ISO and pattern formatting.
- `Extensions/Toml`: TOML 1.1 reading and writing, with typed decoding into structs, `Table(string, V)`, `Toml_Value` and arrays of tables.
- `Extensions/Grpc`: gRPC clients and servers over HTTP/2, with generated Protobuf service types.
- `Extensions/Gltf`: load, validate and write glTF and GLB; unpack accessors, compute node matrices, and read and write typed material and light extensions.
- `Extensions/Archive` (ZIP and TAR), `Unicode_Text` (normalization and segmentation), `Uuid` (RFC 9562) and `Vt` (terminal sequences).
- `Extensions/Json`: `from_json` decodes a `Json_Value` tree, `to_json_value` encodes into one, and `json_remove` removes keys.
- `Extensions/Time`: `first_of_year` and `last_of_year`.
- `Extensions/Environment`: `output_directory` and `output_path` for generated test data (`JACKET_OUTPUT_DIR`, else `target/`).
- `WebSocket` runs on fibers, `Deflate` handles sync-flushed messages and `Http` routes protocol upgrades.
- `Image` reads a PNG or JPEG's size and format without decoding it.
- `jailint` infers more lifetime facts from procedure bodies, and points findings at the allocation.
- `jailint`: new `union_read` check (pedantic, off by default) for reading a union member without checking its tag.
- Foreign procedures declare that they free, exit or write output with notes; generated bindings turn header comments into doc comments.
- `jacket doc` documents declarations that a module's `#insert` generates, tagged "generated".
- `jacket doc` takes compiler flags after `--`, publishes `[doc] files` at the site root, and takes a separate tab icon (`[doc] icon`).
- New logo and icon for the docs site, VS Code extension and `.jai` files.
- Docs site: search opens in a dialog, the module list works on phones, and lint rule pages show each example's finding and fix.
- The language server reports indexing progress and watches files.
- Stdlib benchmarks run with `jacket bench`.
- `@should_fail("a", "b")` passes if any one of the texts is in the failure.
- Editor and `jailint` time limits also stop slow compiler work, not just compile-time code.

### Improved

- `Postgres`, `Variant`, `Protobuf` JSON enums, `jaifmt` settings and the typed Postgres macros generate their code at compile time instead of walking type info at run time. `Variant ==` is about 5x faster, Postgres array arguments about 1.8x, and `copy_in` allocates far less.
- `Csv` reads chunked input about 2.2x faster and trimmed input about 1.7x faster.
- `gltf_extension` is about 2.5x faster.
- `from_json` allocates nesting frames only past 16 levels.
- `jacket test` builds missing conformance test data on a fresh checkout instead of failing, and says what to run when offline.
- `jacket test --coverage` counts lines in `module.jai` on Linux, and debuggers show the right file.
- Fix previews show only the changed lines.
- Fewer false lifetime findings for freed structs, cast pointers and fields stored elsewhere.
- More tests write scratch files under `JACKET_OUTPUT_DIR`.

### Breaking changes

| Was | Now |
| --- | --- |
| Comparing an integer variable with a float variable (`n < x`) compiled | Error with a `cast` suggestion, unless the float type holds every value of the integer type |
| A relative `JACKET_OUTPUT_DIR` was relative to the working directory | Relative to the checkout, in every tool |
| `write_archive` and `copy_entry` took an `Io.Writer` | They take an `Archive_Writer` |
| `fetch_all`, `copy_in` and `Variant` accepted a struct with an unnamed member that owns memory | Compile error |
| `deflate_sync(...)` | `deflate_sync(..., window_bits)` |
| `toml_encode` counted depth differently from `write_toml` | Both count scalars and arrays of tables, with the root at 0 |

### Fixed

- `Default_Allocator` on arm64 reports a bad free or resize instead of corrupting the heap.
- The memory debugger forgets `Pool` and `Flat_Pool` allocations after a reset; call `release_all_allocations` for your own allocators.
- `#run` constants no longer embed host addresses, so identical builds match.
- A union in a browser compile-time constant keeps its bytes.
- Failed `#insert` code is not re-run on every lowering round.
- An unused struct with a wrongly typed default value is reported.
- `#modify` bodies show under their own file in debug info and coverage.
- Many short threads in `#run` no longer grow the interpreter's thread table; reused thread handles are rejected.
- `WaitForSingleObject` and `CloseHandle` on closed handles fail cleanly; `pthread_detach` during a join makes the join return `EINVAL`.
- A macro reading a call's code sees an `Any` argument's real type.
- Metaprograms no longer rescan every procedure for each message.
- `jailsp` checks a file under every program that reaches it, and flags files that no program loads.
- The language server no longer reports false errors with `#caller_code` or in `#run`-only procedures, merges diagnostics across programs and notices files changed on disk.
- `jailint` lints test files with program parameters as programs, finds sibling modules in `modules` folders, and honours `only(...)`, `skip_on(...)` and other test header notes.
- `jailint` reports incomplete programs as `warning[lint-incomplete]`.
- `jacket test --coverage` fails when a test leaves no coverage data instead of under-counting.
- `jacket test` fails when it can't read doc comments, and gives install hints for missing `python3` or a failed fixture build.
- `jacket test --interp` keeps fewer idle compilers waiting, and they no longer poll.
- `jacket test` reads `-I` and `-import_dir` like the compiler does.
- `jacket test` no longer builds fixture data just because a comment names a fixture path.
- `jacket doc` finds a library's own imports, follows aliases into `-import_dir` modules, and passes `--check` on types from imported modules.
- `jacket doc` shows every overload and `#if` variant, keeps non-field comments in types, and warns about `#insert`s it can't expand.
- `jacket doc` no longer links names inside `#run` or `#place` operands, leaves `benches/` out, and says when git is missing.
- Docs site: better search ranking, steady sidebar rows, and an outline that tracks your scroll position.
- `Extensions/Protobuf` tests compile in seconds again; quoted note values accept `\uXXXX`.
- `@toml(...)` notes resolve `\n`, `\t` and `\r`.
- `Archive` and `Gltf` work on wasm for in-memory data.
- `Gltf`: local files load on Windows, and hand-built extension lists are no longer freed.
- `gltf_write` rejects extensions missing from `extensionsUsed`.
- `WebSocket` compresses with small negotiated windows instead of sending stored blocks.
- `Http` no longer reuses pooled TLS connections from a freed config, and limits `CONTINUATION` frames.
- `Toml` writes empty tables as headers and `float32` in shortest form, names array elements in errors, and is no longer quadratic on wide tables.
- `Archive` rejects repeated ZIP64 records and handles empty pax values.
- JPEG colours, invalid JPEG scans, incomplete QOI files, and ICO on WASI and Windows.
- `Hash_Map` rebuild threshold, glTF skin validation and `jaifmt` setting migration.
- Struct default overrides, declaration order in struct scopes and contextual expression types. (#57, #58, #59, @ctzcs)

## [0.33.0] - 2026-11-04

### New

- `jailint` finds use-after-free, double frees, returned local addresses and pointers into arrays that may grow, inferred across calls with no annotations. Strict mode (`[lint.lifetimes] mode = "strict"`) also reports what may happen on one path; the [memory safety guide](docs/book/memory-safety.md) shows both.
- `Extensions/Protobuf` turns `.proto` files into Jai types at compile time, with binary and JSON encoding; passes Google's conformance suites.
- `jacket doc` documents any library, configured by `[doc]` in `jacket.toml`, with a new site: guides, tools and lint rule pages, runnable examples, search.
- Building docs runs every example and fails on one that breaks.
- `jaifmt` formats Jai examples in doc comments; `[doc.format]` overrides settings for them. `jaifmt --range` formats only part of a file.
- The language server adds go to declaration and implementation, a type hierarchy, linked editing, range and delta semantic tokens, and formatting.
- `Extensions/Desktop` adds native menus, dialogs and text input; `Extensions/Pty`, `Audio_Stream` and `Iprof_Trace` are new.
- `Extensions/Web` writes HTML pages from compile-time templates and checks their links.
- New examples: a text editor, terminal, music player, image viewer, CHIP-8 emulator, chat server, trace viewer, key-value database, site generator and grep.
- `just docs` and `just run-example` build the docs and run examples.

### Improved

- Faster compiles: quicker lexing and name lookup, and native code generated in parallel pieces.
- The language server answers requests without waiting for a compile; completion on large programs is about four times faster.
- Faster generated code: the LLVM backend marks pointers it can prove non-null and in bounds.
- Lint and format messages link to their docs page.
- `jacket test --changed` runs only the tests a change can affect; a crashed test shows its last output and a stack.
- `Thread`, `Regex`, `Io` and `Extensions/Json` gain helpers for thread groups, shared patterns, line reading and hand-written decoders.
- The browser compiler is half the size.

### Fixed

- Compile-time type info, baked parameters and named imports in several edge cases.
- Errors from a macro body point at the call; errors that could come in any order are reported in declaration order.
- Use-after-free and leaks in `Regex`, `Args`, `UI`, `Jai_Format`, `Postgres`, `Protobuf` and `Image`; leak reports point at the test line that allocated.
- Idle HTTP/2 connections close properly; recursive `make_directory` works with a trailing slash.
- Window DPI on desktop and Windows, and ICO icons build on wasm.

### Breaking changes

| Was | Now |
| --- | --- |
| `Variant(A, B)` cases picked by type only; a type could appear once | cases have names and UPPER_CASE tags: `Variant(struct { email: string; phone: string; })`, or `Variant(Leaf, *Branch)` named `leaf` and `branch` |
| `v.index` (0 = first case), `variant_index(v)` | `v.which` (`.LEAF`, `.BRANCH`... numbered from 0); the tag is a `u8`. A `void` case (`Variant(void, Leaf)`, tag `.NONE`) is the case with no payload; `variant(V)` and `set(*v)` select it |
| `variant_switch(v, handlers...)` | `if #complete v.which == { case .LEAF; ... }` with `v.leaf` |
| `is(v, Leaf)`, `get(v, Leaf)`, `unwrap(v, Leaf)`, `variant_type(v)` | `v.which == .LEAF` and the field `v.leaf`; `get_pointer`, `set` and `variant` stay |
| Json tagged variants with the type name (`{"Circle":...}`) | with the case name (`{"circle":...}`) |
| `@Allocates`, `@WritesOutput`, `@Exits`, `@ReturnsSmaller` and `@ReturnsLarger` on procedures with a body | worked out from the body; these notes count only on bodiless procedures (`#foreign`, `#compiler`), so delete them elsewhere |
| `@TempAllocates` and `@FreesArgument` on every procedure that does it | needed only where the body can't show it: temporary storage reached through something the linter can't follow, or freeing part of an argument |
| `@PushesContext` | worked out from the body; the note is no longer read |

## [0.32.0] - 2026-11-01

### New

- `Http` speaks HTTP/2 over TLS, in both the server and the client.

### Improved

- Docs examples can be edited in place and run.
- Most standard library procedures now have a description and an example, and experimental modules carry an "Experimental" badge.
- The README and the docs pages are shorter and easier to read.
- Docs pages are titled "Name — Jacket", and fields, members and parameters sit in one aligned card.
- The docs list the declarations of binding modules, such as `d3d12` and `nvidia_aftermath`, marked Foreign.
- Module pages list their module parameters in a table at the top.
- `jacket doc` is much faster on large binding modules: the standard library's docs build in seconds instead of minutes.
- A module can skip all of its doc examples on a target with one `// test:` line in its `module.jai`.
- `jaic -check` and `-interp` start faster and use less memory: native code generation now loads only when a build needs it.

### Fixed

- An `Http` HEAD handler can set its own `Content-Length`.
- Programs split into several codegen units no longer fail to link on Linux when a global and a procedure share a name.
- On Windows, writing nothing to a child process succeeds, as it does elsewhere.

## [0.31.0] - 2026-10-31

### New

- A UI library, with widgets, layout, text editing and a WebGPU renderer.
- Standard library docs are online at [matteopolak.com/docs/jacket](https://matteopolak.com/docs/jacket/), with search and examples you can run in the browser.
- `jacket doc` builds that same docs site locally.
- `jacket explain <code>` explains a diagnostic, and every diagnostic now shows its code.
- `-A`, `-W` and `-D` turn warnings off, on, or into errors.
- `jacket test` coverage gains hit counts, an HTML report and a saved baseline.
- More WebAssembly support: files, the working directory and sockets.
- Small language additions: `_ = value;`, `ifx` as a switch, and a second operand for `#exists`.
- `Hash_Table` works as a set, plus new helpers across `File_Utilities`, `Sound_Player`, `Simp` and others.
- New example apps: a text editor, a 2D game and a 3D scene.
- Warnings for code only jaic accepts, so you know what may break with other compilers.

### Improved

- Faster type checking and compile-time execution.
- Semantic highlighting is far faster on large files (a minute down to a tenth of a second).
- Windows programs start faster.
- Faster PNG encoding and memory allocation.
- Clearer errors when an overload rejects a struct literal.

### Fixed

- Many fixes to overload resolution, polymorphism and parsing edge cases.
- Call arguments are evaluated left to right.
- Many standard library fixes, including `Unicode`, `parse_int`, `base64`, sorting, `Random`, `Vector` math and file paths.
- Several Windows fixes, including `File_Watcher` and C runtime loading.
- Fixes in `Tls`, HTTP, `Postgres` and the SDL3 bindings.
- `jaifmt`, `jailint` and rename fixes, and no more slowdowns on long chains of unary operators.

## [0.30.4] - 2026-10-28

### Fixed

- The language server and `jailint` no longer crash on programs whose compile-time code allocates with raw `mmap` system calls on Linux x86-64.

## [0.30.3] - 2026-10-28

### Fixed

- `#asm` `syscall` accepts its argument registers listed after `rax`.

## [0.30.2] - 2026-10-28

### Improved

- A decimal literal that becomes a `float32` with a different value (`x := 16777217.0;`) gets a warning naming the value it becomes.

### Fixed

- Float literals below one no longer count their leading zeros as digits, so `x < 0.000000001` with a `float32` `x` compiles. (#44, @max3a3)
- `*(float.[1.5, 3.5])` takes the address of an array literal instead of making an array of pointers. (#45, @max3a3)
- `long double` math functions such as `sqrtl` link again on Windows.
- Renaming an enum member also renames its uses through another enum's `using`.

## [0.30.1] - 2026-10-27

### Fixed

- On Windows, C libraries built against the DLL C runtime (`/MD`, the Visual Studio default) link again when Clang is on `PATH`, instead of failing with unresolved `__imp_` symbols. (#43, @max3a3)

## [0.30.0] - 2026-10-27

### New

- `jai.compileTime.evaluationBudget` and `jai.compileTime.checkTimeLimit` set the compile-time limits of the editor (user settings only, so a project cannot raise them); when one is hit, a message offers to raise it, show the costs or open the settings. `jailint` takes `--compile-time-budget` and `--check-time-limit`.
- A code lens shows what slow compile-time code costs, `Jai: Show compile-time costs` lists it all, and `jaic -profile_runs` prints the same table.
- HTTP handlers can take a `*Body` and read the request body as it arrives with `read`, `read_all` and `read_json`, so uploads need not fit in memory.
- `max_body` on `get`, `post` and the other route functions sets a body size limit per route; `Json(T)` and `Form(T)` respect it.
- `file_response` and `stream_response` send a file or pushed chunks without buffering the body.
- `created(value, location)` answers 201 with an optional `Location` header.
- `serve` and `start` return a `Serve_Error` that says why a server did not start.
- `jailint` warns about `push_allocator` placed directly in an `#if` arm, where it lasts to the end of the procedure (`push_in_static_if`). Mark your own scoped-push macros with `@PushesContext`.
- `jacket bench` runs `@bench` procedures and compares results against saved baselines, with intervals and allocation counts.
- `black_box` keeps the compiler from optimizing away a value in a benchmark.
- `jaic -doc_comments` prints a library's doc comments.
- `jacket test` takes `compile_fail("text")` to match an expected error by substring, and `JACKET_TEST_DLLS` to put DLLs next to Windows test programs.
- `JACKET_CHECK_TIME_LIMIT` changes the default check time limit of `jailint` and the language server.

### Improved

- The Neovim plugin's `:Jai install` also installs `jacket`, and its prompt names all five tools.
- A runaway `#run` is reported once, at the `#run`, with where it was running, instead of failing everything after it.
- A check that runs past its time limit gives one notice and stops running compile-time code.
- `Expect: 100-continue` is answered when the handler first reads the body, so a refused request never uploads.
- The HTTP server documentation gives the measured memory per idle connection (about 22 KiB for a plain route, 37 KiB for a JSON route).
- `jacket test` finds tests and builds them in one compile in every mode; `--list` and `--interp -os wasm` no longer check the tests first. The Discovery plugin takes no options.
- Faster Json decoding of short strings, faster Hash_Map iteration, string keys and growth, and faster Postgres row fetches.
- Small `inline` procedures are inlined across modules in optimized builds.
- Idle fibers and idle HTTP connections give their unused stack memory back to the system.
- `jaifmt` reads each `jacket.toml` once, so formatting a large tree is much faster.
- `jailint` shows where and why a program stopped compiling.
- Plugin programs run under `-interp`.

### Fixed

- Server notices of the Postgres client go to standard error by default, not standard output.
- Static `#if` arms inside a polymorphic procedure are no longer greyed out.
- Fibers and deep recursion no longer crash with an access violation on some Windows machines.
- Member completion offers the members of every instance of a polymorphic struct, and auto-import follows `using` re-exports.

### Breaking changes

| Was | Now |
| --- | --- |
| `only(.WASM-NATIVE)`, `skip_on(.WINDOWS-ARM64)` in a `jacket test` target list | `only(.WASM, mode = .NATIVE)`, `skip_on(.WINDOWS, cpu = .ARM64)`; `skip_on(mode = .NATIVE)` means any OS |
| `Bytes`, `Text`, `request.body`, `body_text(request)` | a `*Body` parameter and `read_all` |
| `body.name` on `Json(T)`, `Form(T)`, `Query(T)`, `Params(T)` | `body.temporary.name` (the value lives in temporary storage until the response is written) |
| a POST returning a value answers 201 | 200; return `created(value)` for 201 |
| `serve(app)` returned a `bool` and printed the reason | returns a `Serve_Error`; print it with `error_text` |
| `serve(app, address)` | set `app.config.address`, then `serve(app)` |
| `start` returned an `Io_Error` | returns a `Serve_Error` |
| `path_param(request, name)`, `add_header`, `no_content()` | `Path("name", T)`, `with_header`, `status_only(204)` |
| two `bytes_response` and `header` overloads | one `bytes_response` taking a string or bytes; `header(request, name)` by name only |
| `Request` fields `params`, `app`, `chain`, `cursor`, `endpoint`, `query_pairs`, `body` | private; use `query_param`, `header`, `app_state` |
| `config.max_body_size` refused a body in the parser, before routing | it is the default `max_body` of a route |
| `error.detail`, `error.hint`, `error.position`, `error.table`, `error.constraint` and the other `Pg_Error` fields besides `kind`, `io`, `code` and `message` (a 300-byte struct) | `Pg.error_fields(error).detail` and so on; `Pg_Error` is 40 bytes and `get` and the other hot calls return it faster |

## [0.29.0] - 2026-10-26

### New

- The `Extensions/Variant` module: a tagged union over a list of types, with `set`, `get`, `is` and `unwrap`, printing, and support for recursive variants through pointers.
- `Extensions/Json` encodes and decodes `Variant` values, including recursive ones.
- The examples are standalone workspaces under `examples/`, each with its own `jacket.toml`.
- Path patterns in `jacket.toml` (`exclude`, override `paths`, `portable`, `platforms`) accept `[abc]`, `[a-z]`, `[!x]`, `{a,b}` and `\` escapes, and an invalid pattern is reported at its line.

### Improved

- `jailint` uses the nearest `jacket.toml` for each file, so a nested project's settings apply when linting from a parent folder or several roots.
- `jailint` searches the project's `import_path`, like `jaic`, and the language server and the command line now resolve modules in the same order.
- `jacket fmt` reads `[format]` itself, reports a bad value with its file and exits with code 2, and passes the settings to `jaifmt`.

### Fixed

- A struct with a variadic `..Type` parameter can take a pointer to itself, as in `Tree :: Variant(Leaf, *Branch)`.
- A signed constant shifted right by 128 or more folds to `-1`, as at run time.
- A constant float cast to an integer saturates to the type's range, as at run time, instead of wrapping.
- Tab, NUL and other control characters in strings passed to build metaprograms are escaped.

### Breaking changes

| Was | Now |
| --- | --- |
| `jailint` ignored `[project] import_path` | it searches it |

## [0.28.0] - 2026-10-25

### New

- `Windows_Utf8.utf8_to_wide_new` converts a string to a zero-terminated `*u16` allocated with the context allocator.
- `Simp.begin_prepare_text`, `append_prepare_text` and `end_prepare_text` build a run of prepared text piece by piece.
- `jacket test` builds a project's tests once and runs each in its own process, in parallel, with timeouts, retries, filters, sharding, and JSON or JUnit output.
- The `Extensions/Testing` module: `@test` procedures, `expect`/`require` checks with diffs, subtests, temporary folders, and a per-test allocator that fails a test on a leak or a double free.
- Golden-output tests (`name.jai` with `name.stdout`) and compile-fail tests (`tests/compile_fail/`), with `--accept` to update them.
- Doc tests: `jacket test` runs the ```` ```jai ```` examples in a library's doc comments, including those in files the library `#load`s, with `no_run`, `compile_fail`, `should_fail`, `ignore` and platform options such as `only(linux)`.
- Notes on a test set its options: `@timeout`, `@only`, `@skip_on`, `@needs`, `@serial`, `@should_fail`, `@xfail` and more.
- The `Extensions/Image` module decodes PNG, JPEG, QOI, BMP and PNM images, converts between pixel formats, resizes, crops, flips and rotates them, and encodes PNG, QOI, BMP and PPM.
- The `Extensions/Deflate` module compresses and decompresses raw DEFLATE, zlib and gzip data, with CRC-32 and Adler-32.
- The `Extensions/Assets` module's `load_asset` reads a file shipped with a program, from disk natively or fetched from the page in the browser.
- The `WebGPU` module's `webgpu_canvas_size` gives the size of the playground's canvas.
- A spinning textured cube example (`examples/webgpu/textured_cube`) that runs natively and in the playground. (#41, @max3a3)

### Fixed

- The language server no longer hangs on a `for_expansion` or macro whose body expands itself more than once.
- `jaic -interp -os wasm` passes the arguments after `--` to the program.
- A program starts at the procedure compile-time code names with `entry_point_name`.
- `using,map(...)` works on a module import.
- `$T/.[A, B]`, or a constant list of types such as `$T/Allowed`, limits a polymorphic parameter to those types.
- A project's own `Windows` module no longer replaces the one the standard library uses internally, so naming a thread works on Windows with such a project; a module a project replaces is still the one every public library module imports.
- A module import with `using,map(...)` no longer fails when other declarations in the importing module are sized or expanded before its mapper has run.
- A baked argument for a parameter without a declared type is checked against the type of its default, so `#bake_arguments formatFloat(zero_removal = .NO)` finds `.NO`.
- An untyped baked parameter such as `$initialize := true` has the type of its default, so an integer argument no longer selects it over an overload that takes a value.
- Integers compare with a distinct integer type by value, as in `index == handle`.
- An integer computed by `#run` takes the integer type expected where it is written when its value fits.
- `(*value).([4] u8)` reads the value as an array of the size it has.
- A member behind a pointer that a `using` argument holds can be assigned.
- An integer constant of a polymorphic procedure or struct, such as `$CAPACITY: s64`, converts to the integer type it meets.
- Globals whose types come from a module brought in by a later `using`, or from a `using,map` import, resolve in any order.
- The language server counts a lone `\r` as a line break, cancels requests that are still queued, answers an oversized request with an error, and closes a document whose edit it could not apply (telling you) instead of carrying on with stale text.
- The language server accepts `file://localhost/` and `file:/` paths, any language id for a `.jai` file, and a blank line or quoted charset in message headers, and leaves untitled and remote documents alone.

### Removed

- `jai.toml`, `jailint.toml` and `jaifmt.toml` are no longer read; settings live only in `jacket.toml`. `jacket config migrate` is gone, so run it with 0.27 first if you still have the old files.
- `jaifmt.wasm` no longer takes `--config-name`; its config text is always a `jacket.toml`.
- `Jai_Format.parse_config` now reads `jacket.toml` text; `parse_jacket_config` is gone.
- `jaic` no longer explains option and subcommand spellings from before 0.17.
- The installers no longer read the `JAIC_*` variables; use `JAI_*`.
- The installers no longer install releases without `jacket` and `jaifmt`.
- `jailint` no longer takes `--import-dir`, `--os` or `--cpu`; it takes the same spellings as `jaic` (`-I`/`-import_dir`, `-os`, `-cpu`, `-add`), plus `--add`.
- The VS Code extension no longer checks for its old extension IDs.

## [0.27.0] - 2026-10-25

### New

- The `Extensions/Postgres` module: a PostgreSQL client with TLS, SCRAM, pooling, pipelining, `COPY`, `LISTEN/NOTIFY`, deadlines and cancellation.
- Postgres queries are checked against a real database at compile time, which supplies row types, nullability and argument types.
- Postgres migrations are embedded in the program; `generate` writes table structs for an ORM, and `diff` drafts migrations from edited structs.
- Without a database URL, Postgres starts a private throwaway server for compile-time checks.
- The `Extensions/Service` module runs long-lived services that compile-time code can call, such as one holding a database connection.
- The `Extensions/String_Literal` module finds where a byte of a string literal sits in the source, so compile-time checks can point at the exact character.
- The `Extensions/Environment` module reads environment variables, with UTF-8 values on Windows.
- `Objective_C/AppKit` adds `NSWindow.close`, `NSCursor`, `NSSavePanel`, `NSOpenPanel` and `NSPasteboardTypeFileURL`.
- The `Codex` module takes the `USAGE_MODE` parameter, `#import "Codex"(USAGE_MODE = .READ)`.
- `jailint` warns about a `// jailint: allow(...)` comment that names a rule that does not exist (`unknown_allow`), and suggests the closest rule name.
- In a cross build (`-os`, `-cpu`), `#run` code runs against the machine doing the compiling: `OS` and `CPU` there name that machine, the standard library takes its host branches, and the results come back to the program as constants.
- `jailint` reports `total += total + x;`, a compound assignment that applies the operator to its target twice (`misrefactored_assign_op`).
- `jailint` suggests `x > y` for `x >= y + 1` and the other integer comparisons with `1` added or taken off (`int_plus_one`).
- `jailint` suggests `-x` for `x * -1` (`neg_multiply`).
- `jailint` suggests `clamp` for a number kept between two constants with `max` and `min`, `if` and `else if`, or `ifx` (`manual_clamp`).
- `jailint` suggests moving the test of a `while true` loop that begins with `if c break;` into the `while` (`loop_with_break_condition`).
- `jailint` reports `assert(true)` and `#assert true`, which can never fail (`assert_constant`).
- `jailint` suggests `null` for `cast(*T) 0` (`zero_ptr`).
- `jailint` has an opt-in `identical_case_bodies` lint for `switch` cases that do the same thing and could list their values together.
- `jailint` suggests an `if` for a `switch` with a single case (`single_case_switch`).
- `jailint` reports a `continue` that is the last thing a loop does (`needless_continue`).
- `jailint` has an opt-in `bool_to_int_with_if` lint for `ifx c then 1 else 0`, which `cast(int) c` writes without a branch.
- `jailint` has an opt-in `if_not_else` lint for an `if` or `ifx` with a negated condition and an `else`.
- `jailint` reports hex literals with letters in both cases, such as `0xDeadbeef` (`mixed_case_hex_literals`).
- `jailint` has an opt-in `unreadable_literal` lint for long numbers without `_` separators, with a fix that adds them.
- `jailint` reports a stray `;` that ends nothing, such as `x = 1;;` or `if c { ... };` (`unnecessary_semicolon`).
- `jailint` reports an enum whose members all repeat the enum's name as a prefix (`enum_member_prefix`).
- `jailint` has an opt-in lint for `#no_abc`, `#no_aoc` and `#asm` without an explanatory comment (`unchecked_directive`).
- `jailint` has an opt-in lint for exported procedures, structs and enums without a doc comment (`missing_doc`).
- `jailint` has an opt-in lint for modules that write to the program's output (`print_in_module`).
- `jailint` has an opt-in lint for modules that end the process (`exit_in_module`).
- `jailint` has an opt-in lint for `TODO`, `FIXME`, `XXX` and `HACK` comments (`todo_marker`).
- `jailint` has an opt-in lint for procedures with too many parameters, with the limit set by `max_arguments` (`too_many_arguments`).
- `jailint` has an opt-in lint for procedures with too many `bool` parameters, with the limit set by `max_bools` (`excessive_bools`).
- `jailint` has an opt-in lint for a `switch` on an enum that leaves members out without `#complete` or a default case (`incomplete_enum_switch`).
- `jailint` reports comparisons of a masked value that can never hold, such as `(flags & 4) == 1` (`bad_bit_mask`).
- `jailint` reports a shift by at least the bit width of the shifted integer, such as `x << 40` for an `s32` (`shift_overflow`).
- `jailint` reports `for i: 0..n-1` with an unsigned `n`, which runs wild when `n` is zero (`unsigned_range_end_minus_one`).
- `jailint` reports `float32` literals with more digits than a `float32` keeps, such as `31415.92653`, and fixes them (`lossy_float_literal`).
- `jailint` has an opt-in lint for `!(a < b)` on floats, which differs from `a >= b` for NaN (`neg_cmp_float`).
- `jailint` reports `p.*.field` where `p.field` means the same, and fixes it (`redundant_deref`).
- `jailint` reports `cast,force` where the value already has the type or the cast only widens, and fixes it (`unnecessary_force_cast`).
- `jailint` reports `tprint("%", s)` and `sprint("%", s)` with a string `s`, which only copy it (`useless_format`).
- `jailint` suggests `print_to_builder` for `append(*builder, tprint(...))` (`format_push_string`).
- `jailint` suggests `memcpy` for a loop that only copies one array into another (`manual_memcpy`).
- `jailint` suggests `array_find` for a loop that searches an array and breaks on the first match (`manual_array_find`).
- `jailint` suggests a fixed array for a local resizable array that only gets a known number of `array_add` calls (`useless_resizable`).
- `jailint` has an opt-in lint for large fixed arrays in local variables, with the size limit set by `max_stack_array_bytes` (`large_stack_array`).
- `jailint` suggests a struct literal for a struct that is declared and then has its fields set one by one (`field_reassign_with_default`).
- `jailint` has an opt-in lint for `while` loops counted in floats (`float_loop_counter`).
- `jailint` has an opt-in lint for `xx` outside call arguments (`autocast_used`).
- `jailint` has an opt-in lint for `xx` written as a call argument (`autocast_in_arg`).
- `jailint` reports an allocated string that is only compared, measured, indexed or printed, such as `if sprint("%", n) == "7"` (`leaked_temporary`).
- `jailint` reports a pointer into a resizable array that is used after `array_add` or another growing call may have moved the array (`pointer_into_resizable`).
- `jailint` has an opt-in lint for temporary-storage strings, such as `tprint` results, that are kept in a global or struct field or returned (`temp_storage_escape`).
- `jailint` reports a file or string builder that is opened and never closed (`unclosed_resource`).
- `jailint` reports an `allow` comment or `@jailint_allow` note that silences nothing (`unused_suppression`).
- `jailint` has an opt-in lint for a comment that reads as a declaration's docs but has a blank line between them (`detached_doc_comment`).
- `jailint` has an opt-in lint for a local variable that hides a parameter or another local of the same procedure (`shadowed_local`).
- `jailint` reports a `#scope_file` declaration that nothing in its file uses (`unused_private_declaration`).
- `jailint` has an opt-in lint for a `using` of a struct whose members share names with variables already in scope (`using_pollution`).

### Improved

- The language server accepts a request id written as a float with no fraction, such as `1.0`, and answers with the id as it was sent.
- The language server treats a position past the end of a line or file, or inside an emoji, the same way in edits and in requests: it moves to the end or to the start of the character instead of rejecting the edit or request.
- A trailing `/` on a `jaifmt` `ignore` glob, as in `generated/`, now ignores that directory, as it does for `jailint`'s `exclude`.
- `just build` also builds the native libraries and `Bindings_Generator` helpers a release ships, and a missing one in a source checkout says to run it. (#36, @Hkmori15)
- A format string that disagrees with its arguments suggests the fix as an edit: remove the extra arguments, or write a `%` that has no argument as `\%`. A procedure that can end without a `return` points at its closing `}`.
- Syntax errors suggest the fix as an edit and as an editor quick fix: a missing `;`, an unclosed `}` (with a note at the `{`), an unknown escape such as `\q`, and an unterminated comment or here-string.
- Polymorphic calls that cannot infer a type now point at the parameter that declares it and the argument that did not match, and say how to pass the type by name; arrays of different lengths for one `$N` say which length each has, and a `.{...}` or `.[...]` literal that a parameter cannot take points at both.
- An `ifx` of untyped numbers can be assigned to an unsigned type when both numbers fit it, as in `x: u32 = ifx c then 1 else 0;`.
- Conversion and cast errors suggest the fix as an edit: a `cast`, `.*`, `*` or `!= 0` around the expression for a mismatched assignment, argument or operand, a range for `for n`, `cast,trunc` or `cast,force` where a cast needs it, and the result types for a wrong `return`.
- Name errors suggest the fix: a name that a namespaced import such as `M :: #import "Math"` provides gets `M.` (or `using M;`), a missing module member gets the closest export, and a misspelled type member or named argument is fixed in place.
- `jailint` suggests a fix, as an editor quick fix, for far more findings: `almost_swapped`, `approx_constant`, `defer_frees_returned`, `double_free`, `dropped_result`, `duplicate_condition`, `erasing_op`, `identical_branches`, `impossible_comparison`, `integer_division_in_float`, `leaked_allocation`, `min_max`, `no_effect`, `remove_in_for`, `string_literal_write`, `unknown_allow`, `unpaired_lock`, `uninit_read`, `unused_parameter` and `unused_result`; `--fix` also removes `banner_comment` lines.
- Cross builds whose `#run` code starts processes, queries files or detects the CPU, such as a `Build.jai` using `run_command`, work.
- Operators on a struct from a namespaced import, such as `u + v` on `Math.Vector2`, work without `using`, with a warning and quick fix that write the call as `Math.operator +(u, v)`; `operator *[]` and a `.{...}` operand work the same way, and an operator that nothing reaches suggests the import or alias that has it, and only a module that has an overload for those types.
- Errors in calls, declarations and assignments say more: a call with the wrong number of arguments shows the callee's signature and can drop the extra ones, a repeated name points at the first, assigning to a constant or an argument says how to declare or copy it, and enum values, struct literals, lambdas and name counts that don't fit get a note or a fix.
- The language server completes more members (struct constants and parameters through a value, `using` paths, `context` aliases, enum `loose`), follows definitions into `#insert` text, and no longer reports names that a later `#insert,scope` declares.

### Fixed

- In a cross build, a `Long_Double` computed by `#run` is converted to the target's `long double` format instead of failing with a type mismatch, and `#run` code in a file only the target program loads no longer tries to load the target's native libraries.
- `Bindings_Generator` prints C++ virtual methods as a `Name_VTable` record with `#cpp_method` slots, derived records that hold their base with `#as using,except(vtable)` and `#overlay`, and a `Record_method` wrapper for each method. (#39, @max3a3)
- `Bindings_Generator` lays out C bitfields like the C compiler does, in one `__bitfield` field per storage unit, and writes `set_member` and `get_member` procedures after the record; packed records and `#pragma pack` keep their layout. (#38, @max3a3)
- `d3d11`, `d3d12`, `ImGui` and `macOS` records that hold a union or bitfield have the size and field offsets of the C records: `D3D12_ROOT_PARAMETER`, `D3D12_BARRIER_GROUP`, the ray tracing and render pass descriptors, `D3D11_VIDEO_PROCESSOR_COLOR_SPACE`, `ImFontGlyph` and the `mach_msg_ool_*` descriptors.
- `Bindings_Generator` prints a function that returns a procedure, such as `int (*XSynchronize(Display *, int))(Display *)`, so that it can be called; before, the declaration was read as a procedure type.
- The X11 bindings declare `XSynchronize` and `XSetAfterFunction` with the right parameters and `_XGC` with a pointer to its extension data.
- `Windows` declares `WNDCLASSEXA`; `DispatchMessageA` and `DispatchMessageW` return the full `LRESULT`, `SetCursor` and `SetEnvironmentVariableA` return their results, `STATUS_ACCESS_VIOLATION` and `FILE_GENERIC_READ`, `FILE_GENERIC_WRITE` and `FILE_GENERIC_EXECUTE` have the SDK values, `CW_USEDEFAULT` is an `s32`, `BITMAPFILEHEADER` is 14 bytes, and the enums passed to `FindFirstFileEx`, `GetFileInformationByHandleEx` and `SetInformationJobObject` are 32 bits wide.
- `SDL` has the complete C records for `SDL_RWops`, `SDL_UserEvent`, `SDL_SysWMEvent`, `SDL_TouchFingerEvent`, `SDL_MultiGestureEvent`, `SDL_DollarGestureEvent` and `SDL_AudioDeviceEvent`, `SDL_Keysym.unused` and the packed `SDL_AudioCVT` have the C layout, and `SDL_CreateRGBSurfaceFrom`, `SDL_CreateRGBSurfaceWithFormatFrom` and `SDL_ShowSimpleMessageBox` take and return `s32` like the C `int`.
- `freetype`'s `FT_StreamDesc` is the union of `value` and `pointer` that FreeType defines, so a stream can set either.
- `dxgi` error codes such as `DXGI_ERROR_DEVICE_REMOVED` are `HRESULT` values, so they compare equal to the `HRESULT` a call returns.
- The language server no longer reports an error for compile-time code that calls something only a real build can run, such as `BuildCpp`'s `mkdtemp`. (#37, @Hkmori15)
- `a, b = 1, 2, 3;` reports that it has too many values instead of ignoring the extra one.
- `Bit_Array.deinit` empties the array, so a later loop or bit access no longer reaches freed storage.
- `Subtitles` HTML output escapes `&`, `<`, `>` and `"` in titles, speaker names and lines, so text containing them no longer breaks the page.
- `Zip_File_Directory.load_zip_directory` returns `false` for an archive with a bad central-directory signature or a data-descriptor entry, instead of stopping the program with an assertion.
- `PCG.random_get_within_range` never returns a value outside an ordered range.
- A `jacket.toml` or legacy settings file that cannot be read now says why (permissions, not UTF-8, and so on).
- `jailint` finds `manual_index_counter` counters declared inside a `case` body or a `#if` branch.
- A 64-bit signed/unsigned cast evaluated at compile time, `xx` or `cast`, reinterprets the bits instead of failing the range check; the program's own run still checks it.
- `*Node.[first, last]` is an array literal of `*Node`.
- A procedure with a bare polymorphic struct parameter such as `pairs: Table` can still write `Table(string, s64)` in its body.
- A build program with `do_output = false` that reaches `init_plugins` on a branch that does not run no longer fails for the initialization that was never generated.
- A struct with a scalar `#as` member compares as that member when no `operator` takes it, so `a.socket == b.socket` works on a wrapped handle.
- A module's procedures and the same-named procedures of a module it re-exports with `using` form one overload set for its importers.
- Overloads that take constant parameters of different distinct types, such as `($c: Position)` and `($c: Velocity)`, are told apart by the argument's type.
- A global initializer can hold the `data` of a global fixed array, as in `view : [] T = .{0, buffer.data}`.
- `jaifmt` reads the same `jacket.toml` forms as the other tools: single-quoted strings, quoted and dotted keys, and `format = { ... }` inline tables.
- `jacket lint` prints each configuration warning once, not once from `jacket` and again from `jailint`.
- `exclude = [""]` in `[lint]` is reported as an error instead of excluding every file.
- `jailint --fix` keeps a trailing comment when it removes an unused variable or import.
- `jailint`'s `manual_assign_op` no longer turns `a = f() + a` into `a += f()`, which reads `a` before the call instead of after.
- `jailint`'s `needless_bool` no longer rewrites `!(a == b)` to `a != b` for a type that only defines `operator ==`.
- `get_hash` gives `-0.0` and `0.0` the same hash, so either finds the other in a `Table`.
- `Regex` searches given a negative start find nothing, instead of reading before the text.
- `Color_Interpolation` holds the end colors outside the key range instead of extrapolating to NaN or out-of-range values.
- Reverse `utf8_iter` no longer skips stray continuation bytes; it gives the same elements as a forward pass, last first.
- `Subtitles.serialize` writes an event without a parameter or times so it loads back with the same time.
- `llvm_options.function_sections` in `Build_Options` is accepted: on Linux targets every function gets its own `.text.<name>` section.
- A module parameter of an `enum_flags` type takes a combination such as `#import "Mod"(MODES = .READ | .WRITE)`.
- Indexing a constant or a returned struct through an `operator *[]` that takes a pointer, as `Enumerated_Array` does, is accepted.
- A file imported while compile-time code is running can declare `#add_context`, instead of failing because the Context was already laid out.
- An overloaded procedure passed to a polymorphic parameter, `$f: (int, int) -> int` or `$F`, is accepted: the member with the declared type is used, or the first member for `$F`.
- An enum literal such as `.A` passed to overloads that include a struct parameter is no longer reported as ambiguous.
- `operator* :: #procedure_of_call f(...)` can sit next to ordinary `operator*` overloads.
- A struct can have several `_` members.
- A global declared as `f := (x: int) -> int { ... };` can be called.
- `#load` works in code that a procedure body inserts.
- An anonymous `union { ... }` or `struct { ... }` statement in a procedure brings its members into scope.
- `#bake_arguments f(,, allocator = a)` bakes a context field into the procedure.
- Using a polymorphic `#type` alias such as `#type (value: *$T)` as a value is a compile error, not a crash when the program runs.
- Compile-time code can use a declaration from an `#if` in a file added later with `add_build_file`.
- `using,only(...)` and `using,except(...)` work inside an enum body.
- A `#ifx` with a constant condition leaves the other arm out, so its type and contents do not matter.
- Procedures that a file-scope `#insert` declares are checked when something calls them, so a generated overload nothing uses can name things that do not exist.
- `Subtitles` HTML output groups lines into speaker turns with a paragraph per run of dialogue or directions, and a speaker whose turns are split only by an instant with no speaker gets one CSV row instead of two.

## [0.26.0] - 2026-10-23

### New

- `jailint` rule levels can be set per path with `[[lint.overrides]]` in `jacket.toml`.
- `jailint` has an opt-in `cognitive_complexity` lint for procedures with too much nested branching, with the limit set by `[lint] max_complexity`.
- `jailint` reports reading a variable declared `= ---` before anything is written to it.
- `jailint` reports changing a variable that bounds a `for` range inside the loop, which does not change how often it runs.
- `jailint` suggests `PI`, `TAU` and the other `Math` constants over hand-typed approximations such as `3.14159`.
- `jailint` reports passing an array's element count to `memcpy`, `memset` or `memcmp`, which take bytes.
- `jailint` reports returning the address of a local variable.
- `jailint` reports returning a value that a `defer` above frees on the way out.
- `jailint` reports integer comparisons that can never pass together or always pass, such as `x > 5 && x < 3` and `x != 1 || x != 2`.
- `jailint` has an opt-in `magic_number` lint for unexplained numbers in arithmetic, comparisons and assignments, tuned in `[lint]`.
- The VS Code extension warns when `PATH` has an older toolchain than it expects, and can switch to its downloaded one.
- `BuildCpp` builds C and C++ on Windows x64 and arm64, with MSVC or `clang-cl`. (#33, @max3a3)
- `Autorun` runs workspaces on Windows.
- `Deep_Copy` and `Overwriting_Allocator` work on wasm.
- `Vulkan` works on macOS.
- `Extensions/SIMD` detects CPU features at run time, `#target_features` compiles a procedure for extra ones, and `Extensions/Byte_Search` uses 32-byte versions where available.
- The crash handler reports crashes on Windows arm64.
- The crash handler reports stack overflows, including on threads made with `Thread`.
- `IS_CROSS_COMPILING` and `MACHINE_OPTIONS_SIZE` are available as compiler constants.
- `Module.name` reaches a module's `#scope_module` declarations.
- Polymorphic procedure lenses count instances from every program in the workspace.

### Improved

- `String` searches and `compare` on long text, and `array_find` on integer arrays, are several times faster.
- The `Compiler` module's operations run inside the compiler, so they work with any standard library folder.
- A `#compiler` declaration whose records don't fit its operation is reported where it is declared, and `get_build_options` fills a record of any name with that record's own defaults.
- Settings in `jacket.toml`, `jaifmt.toml` and `jailint.toml` apply when the file is saved.
- Typing in one program no longer makes the language server recheck other open programs that don't use the file.
- Polymorphic procedure lenses update without waiting for unrelated programs to be rechecked.
- Struct literal completion lists fields in declaration order and selects the first one left. (#29, @zhylmzr)

### Changed

- `jailint` rules belong to categories (`correctness`, `suspicious`, `complexity`, `style`, `perf`, `pedantic`, `restriction`) that set their default level and can be set as a group in `[lint.rules]`, with `-A`/`-W`/`-D` and in `allow(...)` comments. `correctness` rules, such as `double_free` and `use_after_free`, are now `deny` by default, so they fail the run.
- The `Fuzz` module moved to `Extensions/Fuzz`.

### Fixed

- A constant `#ifx` of untyped numbers can be assigned to an unsigned type. (#35, @max3a3)
- The language server and `jailint --fix` no longer run out of memory on a polymorphic procedure that instantiates itself with ever deeper pointer types.
- An enum value with no name prints as `(enum out of range: N)`, not with the enum's own name.
- `GetRect` and `GetRect_LeftHanded` take `Type_Indicator` as a program parameter, `#import "GetRect"()(Type_Indicator = T)`, shared by every import in the program.
- The `macOS` module declares `OSStatus` and `OSType`.
- `cast(float).5` parses the `.5` as the operand.
- `#overlay(a) b: s64;` works as the single statement of an `#if ... then` in a struct.
- `(#import "Basic").print(...)` works: `#import` can be used inside an expression.
- `#code a.b."c"` accepts a string literal as a member name.
- `#code` ends at a trailing comma, so `.[ #code 2 + 4, ]` parses, and `#code return 5` ends at the call's `)`.
- `using Other;` inside an enum body makes the other enum's names reachable through it, keeping their values, without making them members or shifting the numbering.
- A `return` in code passed to a macro now returns from the function that wrote the code, not from the macro.
- Debug builds check integer casts that change sign, such as `cast(u64)` of a negative number, not only narrowing ones.
- Opening a module file on its own (such as `Extensions/SIMD/module.jai`) no longer reports `#module_parameters` as misplaced.
- `BuildCpp` on Windows accepts `/bigobj` objects and finds Visual Studio's `clang-cl` for the host when targeting another CPU.
- Hovers explain `using,only`, `using,except` and `using,map`.
- `Vector3` and `Vector4` support componentwise `*` and `/`, and `Vector4` gains `multiply`, `distance_squared` and `unit_vector`. (#34, @max3a3)
- Copying or changing procedure code keeps the parentheses around casts.
- An equally good fixed-arity overload is chosen over an empty variadic one, and `[]u8` over `[]$T`.
- Nested `using` array fields no longer report a false recursive-size error.
- Completion suggests struct fields inside generic call arguments, such as `array_add(*a, .{})`. (#30, @zhylmzr)
- Code after an empty `case` is no longer shown as unreachable.
- Changing VS Code settings while the language server restarts no longer logs errors.
- Restarting the language server no longer logs "document is not open" errors.
- Compile-time code that runs before the context is set up no longer breaks later compile-time code.
- Unsupported target options set by a build program are reported as errors.
- A `jacket.toml` key written outside its section, such as `import_path` or `build_files`, now says where it belongs.
- The build status line no longer shares a line with output from compile-time code that runs a shell or other native code.
- `#type` aliases can use type variables, as in `#type (value: *$T, body: Code)`.
- `#bake_arguments` keeps `$T` of a baked parameter, including a procedure passed for a parameter that names `T`.
- `#if` accepts float and `Code` constants, including an omitted `$children := #code,null`.
- `for a..b` accepts ends of different integer types.
- `a, b += 3, 4` works on lists of targets.
- Parameters written as a bare polymorphic struct, such as `(a: Table, b: Table)`, each take their own instance.
- `x, y = xx a, xx b` converts each value to its own target's type.
- `a, b:, _ = f()` discards the value of `_`.
- A `#modify` block can assign a `$x := value` parameter.

## [0.25.0] - 2026-10-21

### New

- The prelude file can be set with `JAIC_PRELUDE` or the `jai.stdlib.prelude` editor setting.
- A standard library folder whose prelude is a root `Preload.jai` is found without settings.

### Fixed

- `#assert,stallable` parses.
- `#asm` accepts a `?T` size before a memory operand, as in `mov?T [p], v;`.
- `jailint` no longer reports `if flag && DEBUG` and similar target checks as constant conditions.

## [0.24.0] - 2026-10-21

### New

- `Math` has `Quaternion` arithmetic operators. (#25, @max3a3)
- Completion suggests the remaining fields inside struct literals, including `x: Foo = { }`. (#24, @zhylmzr)
- `for:` accepts a path to a `for_expansion`, like `Module.name` or `value.Walk`. (#23, @max3a3)
- `Bindings_Generator` binds C++ virtual methods on Linux and Windows, so headers like Slang's generate there too.

### Improved

- `jacket.toml` settings are checked: unknown keys are reported and ignored.
- Completions that fit the expected type are listed first.
- An untaken `#if` arm fades together with its header in editors.
- Metaprograms that build large programs use much less time and memory.

### Fixed

- `Bindings_Generator` works from release installs, including on Windows, reads C++ headers as C++, and calls C++ methods from Windows DLLs. (#26, #27, #28, @zhylmzr, @max3a3)
- Go to definition no longer causes "document is not open" errors in folders reached through a symlink.
- Opening a module's `module.jai` in the editor no longer reports `#module_parameters` errors.
- A closed window no longer breaks buffer swaps or GL context selection.

## [0.23.0] - 2026-10-20

### New

- `Extensions/Hash_Map`: a faster hash map that never stores a key twice. (#17, @xingxingtie)
- Five new lints: `dropped_result`, `use_after_free`, `double_free`, `unpaired_lock` and `leaked_allocation` (off by default).
- Many invalid programs are now compile errors, including:
  - ambiguous overloaded calls;
  - writing to a by-value aggregate argument or loop variable;
  - duplicate or non-constant `case` values;
  - `#complete` on a non-enum;
  - loading one file twice;
  - name clashes involving `using`.

### Improved

- Untyped values (`.{...}`, `.NAME`, `xx`, untyped `ifx` arms) take their type from the operand, branch or overload next to them. (#20, #21, @max3a3)
- Overload choice picks the closest match and reports ties as errors. (#22, @max3a3)
- The jailint declaration notes have clearer names: `@FreesArgument`, `@RemovesFromArray`, `@ReturnsSmaller`, `@ReturnsLarger`.
- Much faster float parsing and printing, with identical results.
- Faster integer printing, string hashing, UTF-8 decoding and hash table inserts.

### Fixed

- `remove` in a `for` over a hash table drops the entry and keeps the count right. (#18, @max3a3)
- OpenGL windows on Windows pick a usable pixel format, and the GL renderer no longer aborts on GL errors. (#19, @max3a3)
- A core dump when compile-time code aborts the compiler.
- Bit-pattern constants and scalar elements in by-value `for` loops get the right values.
- TLS reads from a fiber, and native cursor creation failures.
- `Random`'s float helpers return correctly scaled values, and a reversed range returns its lower bound.
- A breakpoint on the last statement of a `for` loop stops before that statement runs.
- Several editor fixes.

## [0.22.1] - 2026-10-20

### Fixed

- Installing with Homebrew on macOS works again.
- Editor hovers on polymorphic procedures that are never called and take a baked polymorphic parameter.

## [0.22.0] - 2026-10-20

### New

- `jaic` and `jacket build` show a live build status on the terminal, with `Compiling` and `Finished` lines.

### Fixed

- The browser compiler is about 15 MB smaller and fits static hosts' 25 MiB file limit again.
- `compiler_get_code` prints a `case` that ends in `#through` as code that parses again.
- Reading the macOS clipboard no longer fails when another program changes it during the read.
- Several editor fixes: hovers on polymorphic procedures and their instances, constants whose `#run` failed, the branches of an `if` whose condition has an error, and braces around a broken statement.

## [0.21.1] - 2026-10-20

### New

- `jacket upgrade` updates a script or PowerShell install to the latest release.
- `-exe name` with no folder writes the executable to the current directory.

### Fixed

- Browser and wasm builds have Basic's clock, calendar, `sleep_milliseconds` and `exit`.
- `log` and `log_error` end each message with a newline.
- `#module_parameters` in a program file is now an error.
- C callbacks that take stack arguments work on Windows arm64.
- Several editor fixes: renames, procedure-type results, statements before a switch's first `case`, constants whose `#run` failed, and hovers while a procedure is being edited.

## [0.21.0] - 2026-10-19

### New

- Two new lints: `constant_condition` (a condition that is always true or false) and `string_literal_write` (writing into a string literal).
- Inlay hints for `it` and `it_index` in `for` loops.
- Code after a call that never returns is faded as unreachable.
- `jaifmt --version` and `jaifmt --is-ignored`.
- `-timings` shows memory allocated per phase.

### Improved

- Rename in the editor is more complete (overloads, polymorphic parameters, loop variables and more) and refuses names it can't find.
- Hover and go-to-definition work in more places, including code not checked yet and module aliases.

### Fixed

- Release archives were missing native libraries, most visibly on Windows. (#13, @max3a3)
- Writing into a string literal at compile time is now an error instead of silently changing the literal everywhere. (#14, @xingxingtie)
- Multisampled OpenGL windows on Windows. (#15, @max3a3)
- `String.tprint` and other Basic procedures through `String`. (#16, @Hkmori15)
- `jacket run` runs the executable the build actually produced.
- Several error messages point at the right place, and a few invalid programs are now rejected.
- An editor hang on structs that refer to `#this`.

## [0.20.0] - 2026-10-19

### Highlights

- **`jacket`, one command for the toolchain.** `jacket build`, `check`, `run`, `lint`, `fmt` and `lsp` are drop-ins for `jaic`, `jailint`, `jaifmt` and `jailsp`: every argument, single-dash Jai flags included, reaches the tool exactly as typed. What `jacket` adds is the project: with no `.jai` file named it builds the configured or inferred entry file. `jacket new`, `init`, `config`, `clean` and `version` are its own. It ships in the release archives, the installers and the Homebrew formula. See `docs/tools/jacket.md`.
- **One config file, `jacket.toml`.** Its `[project]`, `[toolchain]`, `[lint]`, `[format]` and `[experimental]` tables replace `jai.toml`, `jailint.toml` and `jaifmt.toml`, and `jaic`, `jacket`, `jailsp`, `jailint` and `jaifmt` read the same file. The old files still work; the first `jacket` command next to them writes `jacket.toml` (never under `CI`, never deleting anything), and `jacket config migrate [--dry-run]` does it on demand.
- Entry files are inferred the same way everywhere: the configured entry, then `build.jai` / `first.jai`, then `main.jai` / `src/main.jai`, then `module.jai`.

### Added

- `jailsp` completes a procedure as a call when the client takes snippets: `name($0)` leaves the cursor inside the parentheses and opens parameter hints, `name()$0` for a procedure without parameters. Parentheses are left out where the procedure is a value: before an existing `(`, after `*` or `#procedure_of_call`, inside `type_of(...)`, in a `::` or global `:=` initialiser, and in type positions. Setting `jai.completion.callSnippets` (`completion.callSnippets` in the server's options): `addParentheses` (default), `fillArguments` (a placeholder per required parameter) or `none`. Also in the Neovim plugin as `completion.call_snippets`.
- `jailsp` offers postfix completions after a value: `flag.if`, `.while`, `.for`, `.return` (at the start of a statement), `.not` and `.ref`, which rewrite the whole expression (`if flag { }`, `!flag`, `*flag`).
- `jailsp` shows `// name` as an inlay hint after the closing brace of procedures, structs and enums of 25 lines or more. Setting `jai.inlayHints.closingBraceMinLines` (`0` turns it off), also `inlay_hints.closing_brace_min_lines` in the Neovim plugin.
- `jailsp` completes `if`, `for` and `while` at the start of a statement as a skeleton with the cursor in the body, and `case` inside the braces of `if x == {`.
- `jailsp` fades code that can never run: statements after an exit, branches and loops a condition rules out (also by integer ranges and narrowing), `case`s a value cannot select, and `#if`/`ifx` arms that were not taken. They arrive as `unreachable` hints tagged `Unnecessary`, with no squiggle.
- The browser formatter reads `jacket.toml`: the playground driver finds the nearest `jacket.toml` or `jaifmt.toml`, and `jaifmt.wasm --config-name jacket.toml` takes `jacket.toml` text.
- A misplaced `remove` says why it cannot apply: the loop is over a fixed-size array (with the `[..]` and `[]` types that would work), a range of numbers or is a `while` loop, or there is no enclosing loop. It used to say only that `remove` is valid inside a for loop over an array. (#12, @zhylmzr)

### Performance

- Source files are lexed and parsed on worker threads ahead of type checking. Workers crawl the `#load` and `#import` graph from the main file, and type checking takes each finished file from a shared cache. Output is identical to a serial parse. `-serial_parse` turns the workers off, and `-parse_threads N` sets their number (default: cores - 1, at most 4).
- Name lookup no longer copies `using` and import lists on every lookup, skips exported-`using` probing for modules that have none, and remembers scopes whose imports hold nothing under a name.
- On macOS, LLVM's own C++ allocations also go through mimalloc.
- Finding procedures that need no stack-trace instrumentation uses one parallel scan and a worklist instead of repeated passes.

### Fixes

- In a polymorphic procedure that nothing calls, a declaration initialised by a call to another polymorphic procedure (`found, index := array_find(array.*, item)`) got the type hint `: ?` and a `?` hover, because the editor refused the call. The call now takes the callee's signature with the caller's own `$T`, so the hints read `: bool`, `: s64`, `: T`, `: [] T`; a hint is never `?`. (#11, @zhylmzr)
- `jailint --allow-incomplete` prints how many programs did not compile completely on the target instead of one line for each; `-v` lists them.
- A baked `$xs: [$N] T` parameter takes `$N` from the element count of a constant array view (`xs :: #run make()`), where it used to say "array kind mismatch".
- Assigning to an indexed expression (`=` and the compound assignments) on a type with `operator *[]` calls it and writes through the returned pointer, where it used to say "cannot assign to a value of type"; reads keep using `operator []`. (#8, @max3a3)
- A `[$N] T` parameter takes `$N` from the element count of an untyped `.[...]` argument or default (`f(.["a", "b"])` makes `N` 2), where it used to say it could not infer `$N`. A default `.[...]` whose length differs from the inferred count is an error at the default; `[$N] $T` still cannot get `$T` from an untyped literal. (#7, @max3a3)
- Vectors, quaternions and square matrices of the `Math` module compare with `==` and `!=`, where it used to say no `operator==` matched.
- `a op= b` is `a = a op b` when no `operator op=` accepts the operands (`v /= 2.0` with only `operator /= (*Vector2, Vector2)` and a `Vector2 / float`), where it used to be a no-overload error.
- A `for_expansion` taking `*T` iterates a `T` value through its address when other `for_expansion` overloads in scope have polymorphic first parameters that do not match, where it used to say none matched.
- A `[$N] T` module parameter with a `.[...]` default has the default's count when the import gives no value, and can be forwarded to another module's parameter.
- An overload that is not polymorphic is preferred to `$T` when the argument needs only a mild conversion (a wider integer, a pointer to the struct); an integer is still not made a float for it.
- An untyped `.{...}` argument no longer matches a `string` or other built-in aggregate parameter whose members its values cannot fill (an array literal for `data`).
- `value[xx x]` on a struct with `operator []` casts to the parameter of the overload picked for the struct, where it used to cast to an integer.
- In `jailsp`, a statement missing only its `;` at the end of a line keeps working: goto-definition, hover and highlighting work on it, and the error is shown on its last token instead of covering the statement's first name.

### Breaking changes

| Before | Now |
| --- | --- |
| `jai.toml`, `jailint.toml`, `jaifmt.toml` | `jacket.toml` (the old files are still read, with a hint to migrate; a `jacket.toml` in the same directory wins) |
| `jai.toml` `build_files` | `[project] entry` |
| `JAIC_PARSE_THREADS=N`, `JAIC_SERIAL_PARSE=1` | `-parse_threads N`, `-serial_parse`; `[experimental]` for projects |
| `JAIC_CODEGEN_UNITS=N` | `-codegen_units N` (`-no_split` for 1); `[experimental] codegen_units` |
| `JAIC_PROFILE=1`, `JAIC_PROFILE=ops` | `-profile`, `-profile_ops` |
| `JAIC_COVERAGE=FILE` | `-coverage_file FILE` |
| `JAIC_VERIFY_IR`, `JAIC_SPLIT_UNITS`, `JAIC_NO_SINK`, `JAIC_NO_FLOW`, `JAIC_DUMP_OPS`, `JAIC_BODY_PROBE`, `JAIC_BODY_ORDER`, `JAIC_O0_PASSES` | `-dev_verify_ir`, `-dev_split_units`, `-dev_no_sink`, `-dev_no_flow`, `-dev_dump_ops`, `-dev_body_probe`, `-dev_body_fifo`, `-dev_o0_passes` (for working on the compiler; may change) |
| `JAIC_CODEGEN_UNITS=4` for CI's native tests | `JACKET_TEST_CODEGEN_UNITS=4` (the test helpers pass `-codegen_units 4`) |

Kept: `JAIC_STDLIB`, `JAIC_NATIVE_LIBS`, `JAIC_LINKER`, `JAIC_AR`, `JAIC_CACHE_DIR`, `JAIC_MEMORY_LIMIT`, `JAIC_DIAGNOSTICS`, `JAIC_DSYM`, `JAIC_COVERAGE_DIR`/`JAIC_COVERAGE_FILE` (read by the instrumented program), `JAIC_SANITIZER_CC`, `JAIC_WASM_LD` and the installer variables. They locate things on the machine or are read where a flag cannot reach, rather than tuning one project.

## [0.19.1] - 2026-10-18

Restores stdlib compatibility and makes `jaic` faster. Several stdlib changes in 0.19.0 changed observable behaviour; they are reverted, and UTF-8 decoding of malformed input is restored.

### Performance

- `jaic` uses mimalloc instead of the system allocator, which makes checks and builds about 7–13% faster (a 60k-line check takes 137 ms instead of 154 ms).

### Fixes

- `split_from_right(s, byte)` returns `(false, "", s)` again when the byte is absent.
- `scan` checks the `%` that `%%` matches but leaves it unconsumed again.
- `Sort.quick_sort` is no longer deprecated, and `Sort` no longer exports `intro_sort` or `heap_sort`. `quick_sort` keeps the faster introsort from 0.19.0, and its key form still computes each key once. `IntroSort.intro_sort` is unchanged.
- Strict `character_utf8_to_utf32` again reports only the bytes before a bad continuation byte as consumed, which is 0 when the first continuation is bad.
- `character_utf32_to_utf8` encodes surrogates (U+D800 to U+DFFF) as themselves again.
- `find_index_from_left(s, substring, start_index)` asserts on a negative `start_index` instead of treating it as 0.
- `Window_Creation` builds for Android again instead of failing with an `#assert`.
- `character_utf8_to_utf32` decodes malformed input to the payload bits of its bytes: a continuation byte without its `10` marker contributes its low six bits, and a stray continuation byte decodes as 0 in one byte, also in strict mode.

## [0.19.0] - 2026-10-18

### Highlights

- **`jailsp` keeps up with typing.** In this repository a keystroke is re-analysed in about 60 ms (it was about 700 ms when editing a stdlib file), and the first hover or completion answers in under 10 ms instead of about half a second. The server keeps its `#load` graph and per-module indexes across edits instead of rescanning the stdlib, and workspace symbols no longer resolve every file path. On very large single programs the remaining cost is the full type check.
- **Faster default builds.** Library files skip the `#if OS`/`CPU` branches the target rules out while they are lexed and parsed, which removes most of an empty program's front-end time. Default builds are about 10% faster, and small leaf procedures no longer get a stack-trace node, so debug executables run up to 13% faster.
- **Faster compile-time string code.** `String_Builder` appends, integer printing and float formatting take far fewer steps, so string-heavy `#run` code runs about twice as fast.
- **Stdlib and `#load`ed files analyse correctly.** A file inside a standard library tree is checked against that library, so its `internal/...` imports are allowed. A file that another module `#load`s is checked as part of that module.
- **New lint: `excessive_nesting`.** `jailint` reports blocks nested deeper than `max_nesting` (also `--max-nesting`).
- **Coverage builds.** `jaic -coverage` builds a program that records which code ran; `tools/coverage/report.py` turns that into line and function coverage. See [coverage](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/tools/coverage.md).
- **Fuzzing builds.** `-sanitize fuzzer` (with `address`) instruments a program for libFuzzer and links its engine. See [sanitizers](https://github.com/matteopolak/jacket/blob/main/docs/targets/sanitizers.md).

### Breaking changes

- `split_from_right(s, byte)` returns `(false, s, "")` when the byte is absent, as the `string` overload and `split_from_left` already did. It returned `(false, "", s)`.
- `scan` consumes the `%` that `%%` matches, as `scan2` does. `scan("%%", "%")` now succeeds; it used to fail on the unconsumed byte.
- `Sort.quick_sort` is deprecated. The comparator form was a heap sort and the key form an insertion sort. Use `intro_sort` (a real introsort, also in `Sort`; the key form computes each key once and keeps equal keys in order) or `heap_sort`. `quick_sort` forwards to `intro_sort` for one release.
- Strict `character_utf8_to_utf32` reports at least the lead byte as consumed when a continuation byte is invalid (it could report 0). The consumed count for such input is now 1 or more.
- `Window_Creation` fails with a clear `#assert` on Android instead of leaving its procedures undefined.

### Fixes

- A decode loop over invalid UTF-8 no longer stalls on a bad first continuation byte.
- `character_utf32_to_utf8` encodes surrogates (U+D800 to U+DFFF) as U+FFFD.
- `find_index_from_left(s, substring, start_index)` treats a negative `start_index` as 0 instead of reading before the string.
- `table_find_multiple` probes from the key's slot instead of scanning every entry, and a `REFILL_REMOVED = false` table no longer doubles under remove/add churn.
- Substring search skips to the first byte of the substring, about ten times faster on large text.
- A declaration whose initializer has an error still declares its name, so one mistake no longer causes a cascade of "unknown identifier" errors.
- Completions rank named arguments first, then locals, the file's own names, the rest, internal names and auto-imports. (#5, @PowerUser64)
- In auto-import, a workspace's own stdlib is offered only through its public modules.
- `jailint` and `jaic` render diagnostics in linear time, so a file with thousands of findings no longer takes seconds to report. `jailint` also caches neighbouring files between runs.
- The interpreter runs compile-time code faster: dead local setup is removed, jumps are straightened, and copies, fills and tests use dedicated operations.
- On Windows, a compile-time call no longer loses the program's last error while the interpreter sets up a frame, and a failed check is reported at its own line.
- A compile-time call into a foreign library that is missing names the library.
- Path completion works inside a closed `#import "..."` and with `,file` and `,dir`; a completion after `.` with no expected type is about ten times faster.
- `Machine_X64` can be imported on every target, with feature checks that report no features and no-op hints off x64.
- A missing `#import,file` prints only its path in the diagnostic.
- `#run` with no result as a constant's value now says that it has no result.
- `Input` keeps its per-frame arrays on the default allocator when a program sets the context allocator to temp.
- `Simp` resolves its GL procedures once per context instead of on every draw.

### For tool authors

- `jaic` exposes more of what the editor tools need, and `jailsp` and `jailint` now use it instead of their own copies: `jaic::project` (settings, directive scan, load closure, root resolution, loader graph), `jaic::paths` (normalisation, canonical caches, stdlib discovery), `jaic::source::LineIndex`, `jaic::lexer::lex_with_trivia` (comments), `#asm` block lookup, and `ide_facts::cursor_context`.
- The message callback receives a `ReportSeverity` (`ReportSink`).

## [0.18.0] - 2026-10-17

### Highlights

- **New name, same tools.** The repository is now [matteopolak/jacket](https://github.com/matteopolak/jacket). `jaic`, `jailsp`, `jaifmt` and `jailint` keep their names, and so do the crates. (#3, @fenginsc)
- **Workspace trust.** In an untrusted folder, `jailsp` checks your code without running any of its compile-time code (`#run`, `#insert`, build metaprograms). VS Code follows its own workspace trust setting; in Neovim, pass `trusted = false` to `setup()`. See [workspace trust](https://github.com/matteopolak/jacket/blob/main/docs/editors/workspace-trust.md).
- **`jailint` is several times faster on large trees.** It lints each file once and compiles programs in parallel (`-j`). `--allow-incomplete` lets you lint a tree where some modules only build on another OS.
- **Better switch completion.** The "add missing cases" action now works on every kind of `if x == { case ...; }`, and its error covers the switch's header instead of the whole block.
- **Native console colours on Windows.** `Print_Color` sets console colours through the Windows API, so they also work in consoles that don't understand ANSI escapes.

### Breaking changes

| What | Was | Now |
| --- | --- | --- |
| VS Code extension | `matteopolak.jai-toolchain` (and `matteopolak.jai` before that) | `matteopolak.jacket`. It offers to uninstall the old one, and your `jai.*` settings carry over. |
| Neovim plugin | `matteopolak/jai.nvim` | [`matteopolak/jacket.nvim`](https://github.com/matteopolak/jacket.nvim). The `jai` Lua module and the `:Jai` command are unchanged. |
| Homebrew | `matteopolak/tap/jai` | `matteopolak/tap/jacket`. `brew upgrade` moves you over. |
| Release archives | `jai-<platform>.tar.gz` | `jacket-<platform>.tar.gz` (`.zip` on Windows), unpacking to `jacket-<platform>/`. |
| How `jailint` recognises procedures | by name (`trim`, `min`, `free`, ...) | by a note on the declaration: `@UseResult`, `@Minimum`, `@Maximum`, `@RemovesElements`, `@Releases`. The standard library already has them; add them to your own procedures if you want the rules to apply. See [declaration notes](https://github.com/matteopolak/jacket/blob/main/docs/tools/jailint.md#declaration-notes). |
| ImGui and Curl printf-style procedures (`Text`, `TreeNode`, `curl_msnprintf`, ...) | a Jai `string` format, forwarded through a libffi bridge that releases never shipped | the C functions themselves: the format is a C string and the arguments are C varargs. Pass text arguments as `*u8` (`cast(*u8) "ok"`, `name.data`), and `TextColored` takes `*ImVec4`. The `_CFormat` names are gone. |

Earlier releases have been removed. Install 0.18.0 or later.

### Fixes

- A `*void` converts to a procedure type without a cast, as it should.
- `#no_reset` is accepted alongside other declaration modifiers.
- A variable is never treated as a constant, even when its initializer is one.
- The interpreter runs `memcpy`, `memset` and `memcmp` without extra system calls, so memory-heavy programs under `-interp` run faster, especially on Linux.
- On Linux, a shared library marked `link_always` is no longer dropped by `--as-needed`.
- On X11, an empty clipboard reads as empty text instead of failing, and fullscreen works without a window manager.

## [0.17.0] - 2026-10-13

One `jaic` command line instead of the `run`, `check` and `build` subcommands, with more options for the program being built.

### Breaking changes

`jaic` has one command line, `jaic [options] file.jai [options] [+Plugin ...] [- metaprogram args] [-- program args]`, and no subcommands. A build is the default. See [the command line](https://github.com/matteopolak/jacket/blob/main/docs/tools/cli.md).

| Was | Now |
|---|---|
| `jaic run file.jai [-- args]` | `jaic file.jai -interp [-- args]` |
| `jaic check file.jai` | `jaic file.jai -check` |
| `jaic build file.jai` | `jaic file.jai` |
| `-o path` (the output file) | `-exe name` and `-output_path dir`; `-exe` may carry a directory and extension. `-o` now means an optimized build |
| `--emit-ir file.ll` | `-emit_ir file.ll` |
| `--no-debug-info` | `-no_debug_info` |
| `--timings` | `-timings` (read by `tools/bench`) |
| `--sanitize`, `--target` | `-sanitize`, `-target` |
| `--color never`, `-color` | `-no_color`; `FORCE_COLOR=1` forces colour on |
| `-plug Name`, `-plugin Name` | `+Name`; every argument after it, up to the next `+Name`, `-` or `--`, is that plugin's own option |
| `jaic help`, `jaic version` | `-help`, `-version` |

The old forms are errors that name their replacement, including `jaic run|check|build file.jai`, which prints the equivalent new command. Plugins now receive only their own options (`Metaprogram_Plugins.build_with_plugin_groups`; `build_with_plugins` keeps its shared list). `--` with a build or `-check` is an error.

### Added

- `-add "code"` and `-run "code"` add code to the target program and run code at compile time; `-exe` and `-output_path` name the executable.
- `-o`/`-optimized`, `-od`/`-optimized_debug` and `-very_debug` pick a build flavor; `-no_inline`, `-no_split` and `-no_backtrace_on_crash` switch single behaviors off.
- `-no_color`, `-msvc_format` (`path(line,col): error: message` lines), `-quiet`, `-verbose`, `-no_check` and `-no_check_bindings`.

## [0.16.1] - 2026-10-13

### Highlights

- `-O2` build time now grows linearly with program size: a 250,000-line program builds in 17 s instead of 301 s on 4 cores. See [compile speed](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/compiler/compile-speed.md#fourth-pass--o2-time-grows-linearly).
- Typed `to_json` is 1.2x to 1.5x faster, with byte-identical output.
- TLS streams batch records into fewer system calls, about 10% more throughput per stream.
- `Http/bench/server_bench.jai` reports p50 to p99.9 latency and can run at a fixed request rate.
- New: `Tls.cipher_suite(stream)` and `Tls.ended_without_close_notify(reader)`.

### Fixes

- Windows `Input`: scrolling down, or a cursor or window left of or above the primary monitor, no longer crashes with a cast overflow. (#1, @puchura)
- `Http` client: an https body read until the connection closes ends normally when the server skips close_notify.
- io_uring: a burst of over 128 connections could leave queued connections unaccepted.
- epoll: timers no longer fire up to a millisecond late.

## [0.16.0] - 2026-10-13

### Highlights

- `Extensions/Tls`: TLS 1.2 and 1.3 on a bundled mbedTLS, with the system's trust store on Linux, macOS and Windows. `https://` works in the `Http` client, and `app.config.tls` serves HTTPS. See [tls](https://github.com/matteopolak/jacket/blob/main/docs/extensions/tls.md).
- An idle keep-alive connection costs about 16 KB instead of 35 KB: it holds no read buffer while it waits (`Io.wait_readable`).
- epoll serves 10% to 17% more HTTP requests per second (edge-triggered, one registration per socket); io_uring accepts with one multishot request per listener.
- `Json` parses 1.3x to 1.7x faster and reads floats up to 6x faster (Eisel-Lemire), with float64 printed by Schubfach; results are unchanged.
- Name lookups for the same host share one system call, and lookup threads grow on demand.

### Breaking changes

Names are now consistent across Io, Tls, Http and Json (see [conventions](https://github.com/matteopolak/jacket/blob/main/docs/extensions/extensions-conventions.md)), and internals are no longer exported.

| Was | Now |
| --- | --- |
| `Json.json_error_text(error)` | `error_text(error)` |
| `Client_Error_Kind.TIMEOUT` | `Client_Error_Kind.TIMED_OUT` |
| `Client_Error_Kind.UNSUPPORTED` (for `https://`) | gone: https works |
| `Http.Error_Kind` (the parser's) | `Parse_Error_Kind` |
| `Io.Fiber_Context`, `fiber_init`, `fiber_switch`, `fiber_free`, `Timer`, `Scheduler`, `Pipe_Link` | private to `Io` |
| `Http.header_table`, `header_hash`, `make_header_table`, `HEADER_TABLE_SIZE`, `DAY_NAMES`, `MONTH_NAMES`, `Connection` | private to `Http` |
| `Json.decode_document`, `pair_kind`, `Pair_Kind` | private to `Json` |

Programs that import `Http` now link mbedTLS (about 1 MB).

### Fixes

- `Io`: a lookup answered before its fiber parked, a pipe read whose deadline fired, and an epoll registration the kernel refused no longer wake a fiber twice (`woke a fiber that is not blocked`).
- `Io`: io_uring completions are safe if a completion handler submits more work.
- `Http` client: `close(*response, now = true)` closes the connection instead of draining the body.
- `Tls_Error` text no longer points into the error value, so a copied error keeps its message.
- `Server_Config` documents what 0 and negative mean for each timeout.

## [0.15.0] - 2026-10-12

### Added

- `Atomics`: ordered operations with a `Memory_Order` (`RELAXED`, `ACQUIRE`, `RELEASE`, `ACQ_REL`, `SEQ_CST`): `atomic_load`, `atomic_store`, `atomic_exchange`, `atomic_compare_exchange` and `atomic_fetch_add/sub/and/or/xor`. They compile to single LLVM atomic instructions with the order you name (native and wasm) and run as sequentially consistent in the interpreter.
- `Extensions/Io_Uring` (Linux only): the io_uring kernel interface. Constants, enums and structs are generated from `linux/io_uring.h` by `tools/generators/gen_io_uring.py` with layout `#assert`s; `io_uring_setup/enter/register`; and a `Ring` with `ring_init`, `get_sqe`, `submit`, `peek_cqe`, `wait_cqe`, `cqe_seen` and `probe_ops`. 128-byte entries and 32-byte completions are supported.
- `Extensions/Io`: cooperative fibers on a per-thread scheduler (`io_run`, `spawn`, `yield`, `sleep`, `cancel`) with a bounded `Channel(T)`, `Wait_Group` and `Fiber_Mutex`. Fibers get guard-paged, pooled stacks and their own copy of the context and temporary storage. Not available on wasm.
- The `fiber_init`, `fiber_switch` and `fiber_free` intrinsics switch stacks in native builds (x64 SysV and Win64, arm64) and under `jaic run`; wasm builds refuse them.
- `Extensions/Json`: `to_json` and `from_json` with encoders and decoders generated from your types at compile time, `@json(...)` attributes, exact integers, shortest round-trip floats, strict RFC 8259 parsing checked against JSONTestSuite, and SIMD string scanning. `from_json(Json_Value, text)` gives a dynamic tree, one `free_json` overload set frees decoded values, trees and errors, and `from_json(T, Json_Source)` decodes from a `fill` callback. `from_query` and `from_param` decode URL queries, forms and path text into typed values.
- `Extensions/Http`: a sans-IO HTTP/1.0 and 1.1 codec. Incremental request and response parsers for input in pieces of any size (Content-Length, chunked with trailers, read-until-close, HEAD/1xx/204/304 rules, `Expect: 100-continue`, keep-alive and pipelining) with strict RFC 9112 framing against request smuggling and limits that map to 400/413/414/431/501/505, writers for heads and chunked bodies that choose the framing, a `Date` cache, and SIMD line and field scanning. Checked against llhttp's fixtures, a smuggling table and chunking tests (`tools/stdlib/http_conformance.py`).
- `Extensions/Io` IO: a completion engine with io_uring (Linux 6.1+, with graceful fallback), epoll and kqueue backends (`JAI_IO_BACKEND` forces one), and fiber `tcp_listen`/`accept`/`connect`/`read`/`write`/`close`, file open/read/write, `resolve` on helper threads, `with_deadline`, IO-aware `cancel`, a portable `Io_Error` with `last_platform_code()`, and `io_run_threads` with `SO_REUSEPORT` listeners.
- `Extensions/Io` on Windows (x64 and arm64): I/O completion ports for sockets (AcceptEx, ConnectEx, WSARecv, WSASend, CancelIoEx) and files, and an IoRing for files on Windows 11 22H2 and newer, loaded from KernelBase.dll at run time so older Windows keeps using completion ports. `JAI_IO_BACKEND=iocp` or `ioring` forces one; `backend_reason()` says why a fallback happened. Name lookups work too. The Io tests, which printed a skip on Windows, now run there.
- `Extensions/Io` file thread pool for epoll and kqueue: reads and writes longer than `JAI_IO_FILE_INLINE` bytes (default 32768) run on `JAI_IO_FILE_THREADS` worker threads (default 4, 0 for none) instead of blocking the scheduler's thread, and wake it through an eventfd or an `EVFILT_USER` event. `Backend` gains `.IOCP` and `.IORING`.
- `Extensions/Http` server: `get(*app, "/users/{id}", handler)` registers a plain function; its parameter types (`Path`, `Params`, `Rest`, `Query`, `Json`, `Form`, `Header`, `Header_Optional`, `Bytes`, `Text`, `*Request`, `*State(T)`) say what it needs and are checked against the route at compile time, with errors that point at the route. A radix router with 405/`Allow`, automatic HEAD and OPTIONS and startup conflict detection; return values map to JSON, text, bytes or `Response`; `Http_Error` helpers send RFC 9457 problem documents; middleware and nested groups; `serve` with one scheduler per core, limits and timeouts, keep-alive, pipelining, `Expect: 100-continue` and graceful shutdown on SIGINT/SIGTERM.
- `Extensions/Io`: scheduler-local storage and an interrupt flag (`catch_interrupts`, `interrupted`); `make_pipe`, in-memory duplex streams that honour deadlines and cancellation; `in_scheduler()`. `Reader` and `Writer` are small handles (a data pointer and procedures) over a file, a TCP connection, a pipe or a source of your own (`reader_of`, `writer_of`), and every source has the same operations: `read`, `read_full`, `write`, `write_some`, `read_all` and `close(x, now = false)`. `with_deadline(ms, #code { ... })` is the deadline primitive. `Io.read_json(reader, T)` decodes JSON straight from a stream. See `docs/extensions/io-streams.md`.
- `Extensions/Http` client: a `Client` value (`base_url`, default headers with `set_header`, `timeout`, `max_redirects`, a pluggable `transport`; a zeroed `api: Client;` is ready to use), `send` and the verbs `get`, `post`, `put`, `patch`, `delete`, `head` and `options`, a per-scheduler connection pool, redirects and DNS through Io. Plain http only. A request returns a response with the status and headers, and the body is read from it afterwards with `read_text`, `read_bytes`, `read_json(*response, T)` or, in pieces, `read_some`. A connection goes back to the pool when its body has been read to the end; `close(*response)` releases one that was not. `error_for_status` turns a non-2xx response into an error. Errors are a `Client_Error` (`TRANSPORT`, `TIMEOUT`, `INVALID_URL`, `UNSUPPORTED`, `REDIRECTS`, `DECODE` with the `Json_Error`, `BODY`, `TOO_LARGE`, `STATUS`). Calls made outside `Io.io_run` run a scheduler for that call.
- `Extensions/Http` testing: `test_client(*app)` is the ordinary client wired to an `App` through an in-memory connection, so end-to-end tests need no socket and no `io_run` while the whole stack (codec, keep-alive, middleware, routing, extractors, error mapping) still runs, deterministically. `expect_status`, `expect_json`, `expect_problem`, `expect_header`, `expect_text`, `expect_redirect`, `expect` and `expect_equal` print the request, the response with its body and the caller's location when they fail, and `run_tests` runs named tests with a summary and a non-zero exit code. `test_client(*app, .{ over_tcp = true })` runs the same tests over a loopback socket. `examples/http/crud_test.jai` tests the notes API, now split into `notes.jai` and `crud.jai`.
- `tools/stdlib/http_conformance.py` also builds an echo server and probes it with smuggling shapes, limits and a SIGINT shutdown. `stdlib/Extensions/Http/bench/server_bench.jai` measures requests per second.

### Fixes

- Windows: `Extensions/Io` creates its IoRing with a version that accepts file writes (`IORING_VERSION_3`, 300, when the system has it) instead of always version 2, which refused them, and treats `ERROR_TIMEOUT` from `GetQueuedCompletionStatusEx` as a timeout.
- Windows: `CreateEventW` under `jaic run` now makes a real kernel event, so it can be an `OVERLAPPED`'s `hEvent`; the interpreter's scheduler still waits on it and sees the kernel signal it.
- Windows: the main workspace's default `output_path` uses `/` like `#file`, and `Bindings_Generator` types enums without negative values `u32` for non-Windows targets when run on Windows.
- Windows: `find_visual_studio_in_a_ridiculous_garbage_way` returns the folder of `link.exe` rather than the file, and `find_windows_kit_root` returns the versioned `Lib` folder of the SDK, which is how upstream projects (Focus) build their link commands from them; `find_windows_kit_install_root` is the registry's root.
- Windows (MSVC): the `system_libraries` of a custom link command end with the C runtime libraries jaic's own link names (`msvcrt.lib`, `vcruntime.lib`, `ucrt.lib`, `oldnames.lib`, `legacy_stdio_definitions.lib`), so a command with `/NODEFAULTLIB` such as Focus's links; the third-party smoke test now builds Focus on Windows.
- MinGW cross builds no longer fail in `ld.lld` on globals whose names contain spaces: COFF symbols are not given hidden visibility, which LLVM turned into unquoted `-exclude-symbols:` directives.
- A baked `$loc := #caller_location` default is the location of the call, not of the declaration.
- `string_to_float64`, `string_to_float` and the Json float decoder are correctly rounded: about 1 in 600 random doubles used to parse one ulp off, and float32 results are now rounded once from the digits instead of through a float64. Json shares Basic's conversion; its own copy is gone.
- `from_json` frees everything it allocated when decoding fails (and returns a default value), including the error message of an indexed attempt that was parsed again; a repeated key in a `Hash_Table` object no longer leaks the earlier value. New `free_json(*value)` releases a decoded value.

## [0.14.1] - 2026-10-12

### Added

- `FormatStruct.recursive_long_form_depth`: nested structs inside a long-form struct print in long form too, for that many levels (`-1` for all).

### Fixes

- `Bindings_Generator` enums strip a shared camel-case prefix (with the C names kept as aliases), leave out member comments, print empty structs as `struct {}`, use `s32` for plain C enums on Windows, and print negative values in unsigned enums as hex.

## [0.14.0] - 2026-10-12

### Breaking changes

- `Regex.Static` `Groups` enums name their members in upper snake case, like other Jai enums: `cat|dog` gives `.CAT` and `.DOG`, `hotDog` gives `.HOT_DOG`. Words that spell the same member (`dog|DOG`) fold into one.

### Fixes

- Regex patterns long enough to overflow the wasm call stack no longer crash when compiled.
- Case-insensitive word groups (`(?i)(?<answer>yes|no)`) become enums too.

## [0.13.0] - 2026-10-12

### Highlights

- `Extensions/Regex`: Rust `regex` syntax, full Unicode, linear time. `Regex.Static` compiles patterns with the program and fills typed fields from named groups. See [Regex](https://github.com/matteopolak/jacket/blob/main/docs/extensions/regex.md).
- `Extensions/SIMD`: fixed-width vectors (`u8x16`, `f32x4`, ...) with the same results on every target and real vector instructions in native builds.
- `Extensions/Byte_Search`: byte, byte set and substring search at memory bandwidth, on par with `memchr`.
- Native builds honour `inline` and `no_inline`, and leave stack trace nodes out of more procedures.
- New intrinsics `byte_lookup` and `sign_mask` lower to vector instructions; `#asm` `pshufb` and `pmovmskb` use them.

### Breaking changes

- winget is no longer offered; install on Windows with `install.ps1` or the release zip.

### Fixes

- `for` over a range starting with a directive (`for #char "a"..#char "e"`) parses correctly.
- Constants an `#insert` declares in a struct body are visible to the members after it.
- An `#expand` macro can backtick-declare a name equal to one of its parameters.
- The address of a `#run` struct constant is static, so returning it no longer dangles.
- `type_info` of a generic struct without arguments works, for `#modify` comparisons.
- A `#modify` can name a value polymorph inferred from an argument type (`$N` in `Vec($T, $N)`).
- `size_of` of a non-constant `Type` is a compile error pointing to `runtime_size`.

## [0.12.0] - 2026-10-11

### Highlights

- Projects whose `first.jai` builds a workspace are checked through that metaprogram, so their files hover and go to definition.
- Code under another target's `#if OS == ...` or `#if CPU == ...` branch hovers too: the server compiles for that target when asked.
- Unused polymorphic procedures and macros, named results, `#foreign` parameters and library names now hover.
- Faster and leaner on large projects: an edit in Focus answers in about 0.7 s instead of 1.3-1.7 s, with less memory.
- Compile-time code runs faster, and metaprograms get their messages and syntax trees several times faster.

### Fixes

- `MeowHash` works on x64 and gives the Meow hash 0.5 digests.
- `syscall` works in `#asm` blocks on x86-64.
- `*Name` of a polymorphic struct without arguments is a pointer to it, not an error.
- A loop value named `it_index` no longer causes an internal compiler error.
- Hovering a word right after a non-ASCII character works.
- Modules in the project's own `modules/` folder are checked through the importing program.
- `#scope_module` names are reachable from importers as `Module.name`.
- `#bake_constants` fixing only some polymorphic types keeps the procedure polymorphic in the rest.
- `a, b :: 1, 2;` gives each name its own value.
- A missing `#import,dir` or `#import,file` path is reported as written, with help.
- Freezing uninitialized memory at compile time no longer aborts the compiler.

## [0.11.0] - 2026-10-11

### Highlights

- Hover and go to definition on more names: fields reached through a `using` parameter, named arguments, struct literal fields, `,,` context arguments, a polymorph's `$T` and its uses, `for name:` over a `for_expansion`, `break`/`continue` labels, `a=,` targets, procedure type parameters, tagged union tags and `#place`/`#overlay` targets. Enum names go to their declaration.
- Hover on every directive (a one-line description) and on cast flags such as `trunc` and `no_check`; a polymorphic struct's fields hover with their declaration.
- `examples/ide_coverage.rs` in the language server crate lists the names of a project that get no hover or go to definition.

### Breaking changes

- The language server's compile errors come from `jaic` with codes `check`, `parser`, `lexer`, `source` and `limit` (they were `jai` with `jai-check` and so on), so editors show `jaic(check)`. Filters on the old source or codes need the new names.

### Fixes

- An incomplete `#complete` switch keeps hover and inlay hints inside its cases, and its error has an "Add missing cases" quick fix.
- Hover, signature help and completion show a `#bake_arguments` procedure under its own name, without the baked parameters.

## [0.10.0] - 2026-10-11

### Highlights

- **Neovim plugin**: [jai.nvim](https://github.com/matteopolak/jai.nvim) sets up `jailsp`, `jaifmt` formatting, `jailint` and syntax highlighting, and can download the toolchain for you (`:Jai install`). Install it with `vim.pack.add({ 'https://github.com/matteopolak/jai.nvim' })` or lazy.nvim. See [the Neovim plugin](https://github.com/matteopolak/jacket/blob/main/docs/editors/neovim-plugin.md).
- Jai code in doc comment fences is highlighted by the language server, so every editor colours it.
- Doc comment links reach the fields and parameters of polymorphic structs (`[Ring.items]`).
- The playground tour shows off doc comments in its basics and polymorphism stops.

### Fixes

- Completion shows a declaration's whole doc comment after edits above it, instead of cutting it short.
- Signature help shows docs, with working links, while the call is still unclosed.

## [0.9.0] - 2026-10-10

### Highlights

- Doc comments show as Markdown in hover, completion and signature help, with per-parameter docs. See [doc comments](https://github.com/matteopolak/jacket/blob/main/docs/tools/doc-comments.md).
- Links like `[print]`, `[Basic.print]` and `[Point.LIMIT]` in doc comments resolve: hover, go to definition and clickable links.
- VS Code highlights Markdown in comments, and Jai inside fenced code blocks.
- New `jailint` rules: `broken_doc_link` and `redundant_alias` (`a := f(); b := a;`).
- `index_only_loop` and `manual_index_counter` now cover loops over strings.

### Fixes

- `jailint --fix` no longer rewrites nested index loops into `it - it`.
- Fewer `jailint` false positives in `defer_in_loop`, `unused_parameter` and `self_assignment`.
- The language server no longer crashes showing a completion's docs after an edit.
- Parallel macOS builds into one directory no longer fail writing `.build/` objects.
- A metaprogram re-offering the same `provide_import` no longer hangs the compile.
- `jaifmt` keeps notes with punctuation (`@a!=b`) as one token.

## [0.8.0] - 2026-10-10

### Highlights

- Every case of an `if x == {` switch is type-checked even when `x` is a constant, so the language server shows hover, go to definition and highlighting in all of them.

### Breaking changes

| Was | Now |
| --- | --- |
| A switch on a compile-time constant checked only the matching case, and skipped `#complete` | Every case is checked and `#complete` applies; use `#if` to skip code |

## [0.7.1] - 2026-10-10

### Highlights

- Call-heavy code built at `-O0` runs about 1.6x faster (e.g. a recursive `fib(40)` takes 1.0 s instead of 1.6 s), and code that returns structs by value about 1.7x faster.
- Stack traces cost less: procedures that call nothing no longer record a frame.
- Small struct copies, and division or shifts by a constant, compile to shorter code.

## [0.7.0] - 2026-10-09

Smaller downloads, more checks that catch mistakes, and more of your program visible to compile-time code.

![Release archive sizes, 0.6.2 against 0.7.0: every platform is smaller](https://raw.githubusercontent.com/matteopolak/jacket/main/docs/images/releases/0.7.0-download-size.svg)

### Highlights

- Release archives are 4 to 18 MiB smaller on every platform.
- New warnings for code after `return`, `break` or `continue`, and for procedures that can end without returning a value.
- `get_type_table()` works in compile-time code and lists every declared type.
- Type info marks local structs and lists every procedure constant of a struct.
- `get_build_options()` reports real output paths before a metaprogram changes anything.
- Compiler messages now include procedures nothing calls, and file-level declarations say so.

### Breaking changes

| Was | Now |
| --- | --- |
| A name declared twice in one scope was accepted | An error (procedures still overload) |
| An unknown or mistyped module import argument was ignored | An error |
| `#import "M"` after `#import "M"(FLAG = true)` shared the configured instance | A separate instance with the default parameters |
| `if true return 1;` or `while true {}` as the last statement counted as returning | Warns `not all control paths return a value`; end such loops with a `return` |
| Release binaries kept function names in backtraces | Stripped; build from source for full backtraces |

## [0.6.2] - 2026-10-09

Programs built from source behave better, and type info reports more.

### Fixes

- Focus built from source takes keyboard input, and its open-file dialog no longer aborts.
- A GetRect subwindow's close button closes it.
- `array_view` with a count past the end returns what exists instead of failing.
- Type info reports `#no_padding` structs, structs whose members are all uninitialized, and notes on struct constants.
- A context hook added with `#add_context` shows up in the context's type info before anything uses it.

## [0.6.1] - 2026-10-09

The language server now copes with real projects and very large files, and uses a fraction of the memory.

![Language server peak memory, 0.6.0 against 0.6.1: down by a factor of two to five](https://raw.githubusercontent.com/matteopolak/jacket/main/docs/images/releases/0.6.1-language-server-memory.svg)

### Highlights

- Memory use on large files is down by a factor of two to five.
- Typing stays responsive: diagnostics wait until you pause, and completion no longer recompiles.
- Files up to 32 MiB open; before, large files lost hover, symbols and diagnostics.
- Go to definition reaches struct fields, enum members and the one overload a call uses.
- `.` completes enum members wherever the type is known.
- Projects without a `jai.toml` find their `modules/` folders.
- A large real project (Focus) now gets its first diagnostics in about 0.3 seconds. It never finished before.

### Fixes

- Signature help works for calls through procedure-typed variables and members.
- Workspace symbols list files you haven't opened.
- A `jai.toml` or `jailint.toml` that doesn't parse is reported instead of ignored silently.
- A crash while answering one request no longer ends the server.
- Sanitized builds on Intel Macs keep `file:line` for every frame.

Language server timings can be measured with [the benchmark script](https://github.com/matteopolak/jacket/blob/main/docs/tools/lsp-benchmark.md).

## [0.6.0] - 2026-10-09

Builds with optimizations on compile up to 2.7 times faster, and unoptimized builds of large programs about 1.3 times faster.

![Optimized build times, 0.5.1 against 0.6.0: Focus 12.7 to 7.8 seconds, chess-jai 4.5 to 1.7 seconds](https://raw.githubusercontent.com/matteopolak/jacket/main/docs/images/releases/0.6.0-build-time.svg)

### Highlights

- Faster builds: see the chart, and [compile speed](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/compiler/compile-speed.md) for how.
- `jailsp` completes inside range expressions such as `for i: 0..table.co`.
- `jailint`'s `index_only_loop` also catches loops that fill elements from their index, and offers a fix.
- `self_assignment` and `absurd_comparison` get editor quick fixes.
- Compiler messages `PERFORMANCE_REPORT` and `DEBUG_DUMP` are sent. See [build options](https://github.com/matteopolak/jacket/blob/main/docs/metaprogramming/build-options.md).
- The playground tour runs every stop in order, without waiting for input.

### Breaking changes

| Was | Now |
| --- | --- |
| `enable_split_modules = false` built an optimized program as one module | Still split into parts; set `JAIC_CODEGEN_UNITS=1` for whole-program optimization |
| `File_Change.time_of_last_change` was a `float32` | A `float64` |
| `index_only_loop` skipped loops that write elements from the index | Reports them, so a clean lint run may now warn |
| The playground tour took `--stop`, `--all` and `--help` | It always runs every stop |

### Fixes

- The GPU stop of the tour draws in its own window instead of aborting; without a display it says it skipped. See [WebGPU](https://github.com/matteopolak/jacket/blob/main/docs/extensions/webgpu.md).
- `File_Watcher` no longer misses a change because of float rounding.
- Windows: `JAIC_LINKER` finds the SDK and C runtime libraries outside a developer prompt.

## [0.5.1] - 2026-10-09

### Highlights

- Unoptimized builds compile 1.7 to 2.4 times faster on Apple silicon.
- Compile-time code (`#run`, `jaic run`) is about twice as fast, and calls into C three times.
- Release archives include FreeType, Dear ImGui and MojoShader on every platform, and SDL2 on Windows x64, so programs using them need no setup.
- Library licences ship in each archive.
- On macOS, unoptimized builds no longer run `dsymutil`; objects stay in `.build/` beside the program, so add it to your `.gitignore`.

### Fixes

- C functions that take or return a `Vector2` by value now get the right values (every Dear ImGui function returning an `ImVec2`).
- `-sanitize` reports on Intel Macs show `file.jai:line` again.

See [compile speed](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/compiler/compile-speed.md) for what changed.

## [0.5.0] - 2026-10-09

Programs get checked more thoroughly: `print` format strings, null pointers, notes and clashing names. There is also a command-line parser for your own tools and a much bigger set of editor refactorings.

![jaic warns that a print call has too few arguments for its format string](https://raw.githubusercontent.com/matteopolak/jacket/main/docs/images/releases/0.5.0-print-check.svg)

### Highlights

- `print`-style format strings are checked at compile time. See [format string check](https://github.com/matteopolak/jacket/blob/main/docs/compiler/format-string-check.md).
- Built programs stop with `null pointer dereference` at the offending line instead of crashing.
- New [`Extensions/Args`](https://github.com/matteopolak/jacket/blob/main/docs/extensions/args.md): declare a struct and get a command-line parser with help, suggestions and shell completions. `jaifmt` uses it.
- Editor refactorings: extract into variable or procedure, inline variable, add missing cases or fields, convert `ifx`.
- Call hierarchy, expand selection, pull diagnostics, and rename of struct fields and enum members. See [refactorings](https://github.com/matteopolak/jacket/blob/main/docs/compiler/language-server-refactorings.md).
- A procedure that can end without returning a value warns. See [diagnostics](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/compiler/diagnostics.md#compile-warnings-compilerwarnings).
- New `just` commands for building, formatting, linting and testing the repository. See [Justfile](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/tools/development.md).

### Breaking changes

| Was | Now |
| --- | --- |
| `print("% %\n", a)` ran | A warning; the build goes on |
| `jailint` rule `format_arg_count` | Removed, since `jaic` reports it; delete it from `jailint.toml` |
| `a: int @tag;`, clashing `using` members, identical overloads | Errors; write notes after the semicolon: `a: int; @tag` |
| `jailsp` pushed diagnostics to every client | Clients that ask for pull diagnostics are no longer pushed to |
| Windows `File.handle` was an `s64` | A `HANDLE` |
| Null reads and writes in built programs were not checked | Checked; `Build_Options.null_pointer_check = .OFF` removes the check |

### Fixes

- `jaifmt` help and error messages are clearer, and every flag has a `--no-` form.
- `jailsp` shows type errors for every declaration, not just the first.
- Names from files you have not opened are visible to the language server.
- `jailint` given a file that another program `#load`s now lints it as part of that program.
- C structs now pass correctly in more cases, including packed structs and structs through `...`. See [C ABI](https://github.com/matteopolak/jacket/blob/main/docs/maintainers/native/c-abi.md).
- New `File.file_read_line` and `File.read_stdin_line`; `exit(n)` works in the playground.
- More `Compiler` module procedures work, and more directives reach metaprograms as their own node kinds. See [the Compiler module](https://github.com/matteopolak/jacket/blob/main/docs/metaprogramming/compiler-module.md).
- More `#asm` instructions, and `offset_of` and `is_value_type` are implemented.
- Windows: `#file` and `get_absolute_path` use `/`, and a metaprogram's custom link command handles five or more libraries.
- `rpmalloc` no longer crashes when a new thread allocates.

## [0.4.3] - 2026-10-08

### Highlights

- Auto-import: type part of a name you haven't imported and accept it; the `#import` or `#load` is added. See [auto-import](https://github.com/matteopolak/jacket/blob/main/docs/editors/language-server.md#feature-list).
- A new `jai.toml` names a project's build files and module folders when they can't be inferred.
- Number constants must fit their type: `x: u32 = -1;` and `cast(u8) 300` are errors.
- `print` handles negative numbers in other bases, rounding, `Inf`/`NaN` and unnamed enum values correctly.
- Programs using Simp run from an installed toolchain; the archives now include the image and sound libraries.
- VS Code formats Jai files again after the extension rename.

### Breaking changes

| Was | Now |
| --- | --- |
| `x: u32 = -1;`, `x: s16 = 40000;`, `cast(u8) 300` | Errors; use `cast,trunc(T)` for the low bits |
| A float literal such as `16777216.0` was `float32` | 8 or more significant digits make it `float64` |
| `true + 1`, `a, b := f(1)`, `*5`, a bare `defer;`, repeated member names | Errors |
| `make_look_at_matrix(..., x_is_forward = false)` pointed the camera's right at `-x` | `+x` |

### Fixes

- `Hash_Table.init` and `Random` float draws behave as expected.
- Windows: `jaic build` without Clang uses Visual Studio's linker, not the `link` that Git for Windows installs.
- More invalid programs are reported: bad `using`, enum values out of range, assigning into a constant array.

## [0.4.2] - 2026-10-08

### Highlights

- New archives for Intel Macs (`jai-macos-x64.tar.gz`) and arm64 Linux (`jai-linux-arm64.tar.gz`).
- Built programs target a baseline CPU, so they no longer crash with an illegal instruction on older machines. Set `llvm_options.target_system_cpu = "native"` to tune for your own.
- Build options `jaic` can't act on now warn, and impossible ones are errors.
- Metaprograms can link a workspace themselves with `use_custom_link_command`.
- Several open-source Jai projects build and pass their tests.

### Breaking changes

| Was | Now |
| --- | --- |
| VS Code extension `matteopolak.jai` | `matteopolak.jai-toolchain`; install it and uninstall the old one (it offers to) |
| `ERROR_CONTINUABLE` reports let the build pass | They fail the build |
| Built programs used the build machine's CPU | The baseline CPU |

See [build options](https://github.com/matteopolak/jacket/blob/main/docs/metaprogramming/build-options.md) for what is supported.

### Fixes

- The 0.4.1 Linux `jaifmt` crashed on machines without AVX-512.
- A struct pointer passes where its `#as` pointer member is expected.
- A by-value `for` loop's `it` is the element itself.
- `push_context` without a context works again.
- Passing a null `p.*` as an `Any` no longer stops the program early.
- `File.{ stdin }` works on macOS and Linux, and a `#!` first line is skipped.

## [0.4.1] - 2026-10-07

### Highlights

- New `Extensions/WebGPU` module: one program draws in a window on macOS, Linux and Windows, and in the playground's new **Render** pane. See [WebGPU](https://github.com/matteopolak/jacket/blob/main/docs/extensions/webgpu.md).
- Release archives ship the WebGPU library; nothing else to install.
- New examples: a triangle, a ray marcher and a compute shader.
- `jaic build -os wasm` programs can use threads.
- The playground tour has four new stops, and VS Code highlights `#string WGSL`, `GLSL`, `SQL` and `JSON` bodies.
- The extension is listed as **Jai Toolchain** on the VS Code Marketplace.

### Breaking changes

| Was | Now |
| --- | --- |
| `#import "Jaic_Extensions";`, `"Jai_Format"`, `"Wasi_Runtime"` | `#import "Extensions/Long_Double";`, `"Extensions/Jai_Format"`, `"Extensions/Wasi_Runtime"` |
| `jaic-<platform>` archives | `jai-<platform>` |
| `JAIC_VERSION`, `JAIC_INSTALL_DIR`, `JAIC_BIN_DIR` | `JAI_VERSION`, `JAI_INSTALL_DIR`, `JAI_BIN_DIR` (the old names still work) |

An import of a moved module fails with an error naming the import to write. See [stdlib extensions](https://github.com/matteopolak/jacket/blob/main/docs/extensions/extensions.md).

### Fixes

- The compiler no longer crashes on a bad address from a `#run` or metaprogram.
- Metaprograms that add code every round no longer slow down quadratically.
- `print("%", p.*)` with a null `p` stops with a clear error.
- `jailsp` no longer crashes on builtin constants such as `OS`.

## [0.4.0] - 2026-10-07

A VS Code extension, one-command installs and error messages that say what to change.

![jaic reports a type mismatch with the expected type and a suggested cast](https://raw.githubusercontent.com/matteopolak/jacket/main/docs/images/releases/0.4.0-error.svg)

### Highlights

- New VS Code extension: highlighting, language server, jailint fixes, `jaifmt` formatting and run/build/check commands. It offers to download the toolchain if there is none.
- Install with one command, listed below.
- Errors say what is wrong and what to change, with labels, `help:` lines and colour.
- Built programs check narrowing casts and report failed runtime checks with file and line.
- The language server understands `#asm` and shows size, alignment and padding on hover.
- Unknown names get an *Add `#import`* quick fix.

### Install

| Platform | Command |
| --- | --- |
| macOS, Linux | `brew install matteopolak/tap/jacket` |
| macOS, Linux | `curl -fsSL https://raw.githubusercontent.com/matteopolak/jacket/main/install.sh \| sh` |
| Windows | `irm https://raw.githubusercontent.com/matteopolak/jacket/main/install.ps1 \| iex` |
| Windows | `winget install matteopolak.jai` (once accepted into winget-pkgs) |

The VS Code extension is on [Open VSX](https://open-vsx.org/extension/matteopolak/jai) and attached to this release as `jai-vscode-0.4.0.vsix`.

### Breaking changes

- A procedure that changes a struct or string parameter now changes its own copy, not the caller's variable.
- `jaic build` of a program without `main` exits with status 3 (was 1).
- Out-of-range casts stop the program; use `cast,trunc` for the old behaviour.
- `Bindings_Generator`: `Enum.enumerates` holds declarations, and `Library_Info.name` is the library's file name. Update older generators.

### Fixes

- `jailint` has a new rule, `wrapping_constant`, and `jaifmt` puts a blank line between multi-line top-level items.
- A `#complete` switch stops the program when no case matches.
- A crash inside a C library names the foreign procedure and the Jai line.
- WebAssembly builds get files and directories; Windows native builds get Simp text, GetRect and Sound_Player.
- All four tools take `--help` and suggest the closest option for a typo.
- Many standard library and platform fixes: math, `File`, `Input`, `Clipboard`, Windows and Linux details.

## [0.3.0] - 2026-10-06

The linter arrives: `jailint`, with 31 rules, automatic fixes and editor integration. Also new: WebAssembly output and faster release binaries.

![jailint reports a loop that only uses its index, with the suggested rewrite](https://raw.githubusercontent.com/matteopolak/jacket/main/docs/images/releases/0.3.0-jailint.svg)

### Highlights

- `jailint src/` checks your code; `--fix` applies the safe fixes. Settings go in `jailint.toml`.
- Silence a finding with `// jailint: allow(rule)`.
- Findings appear in the editor with quick fixes, and `source.fixAll.jailint` applies them all.
- `jaic build -os wasm` writes a WASI WebAssembly module.
- Release binaries are built with profile-guided optimisation and run faster; archives include `jaifmt`.
- Your own files are type-checked even where nothing uses them.

### Breaking changes

- Casts no longer push their type into the operand: `cast(float32) (0 - w)` with `w: u16` now subtracts in `u16`. Write `cast(float32) 0 - w` for the old result.
- Building from source needs LLVM 23 and `LLVM_SYS_231_PREFIX`.

### Fixes

- `JAIC_MEMORY_LIMIT=2G` caps what `jaic` allocates.
- `jaic run` writes the executables a metaprogram asks for, like `jaic build`.
- A release `jaic` started through a symlink finds its standard library.
- More `#asm` instructions, and `#intrinsic "llvm.<name>"` for LLVM intrinsics.
- macOS `Input` windows appear, clicks no longer quit and closing the window does.
- Windows: threads and C callbacks work in the interpreter, and MSVC builds write a `.pdb`.
- `jaifmt` builds to WebAssembly, about 35 times faster in the playground.

## [0.2.0] - 2026-10-06

Native Windows executables, debug information, a code formatter and a much richer language server.

![jaifmt turns messy code into formatted code](https://raw.githubusercontent.com/matteopolak/jacket/main/docs/images/releases/0.2.0-jaifmt.svg)

### Highlights

- `jaic build` writes native Windows `.exe`, `.dll` and `.lib` files for x64 and arm64.
- Debug information: set breakpoints by `file.jai:line` and see typed variables in lldb and gdb.
- New formatter `jaifmt`, with `--check` for CI, `--stdin` for editors and `jaifmt.toml`.
- The language server (now `jailsp`) adds inlay hints, references, rename, signature help, folding, workspace symbols and macro expansions.
- `Long_Double` gives C's `long double` at full precision.
- Many more `#asm` instructions.

### Breaking changes

- The language server binary is renamed `jailsp` (was `jai-lsp`).
- Operator precedence follows Jai, not C: `1 << 2 + 3` is 7.
- `cast(T)` and `xx` take a following chain of bitwise operators as their operand: `cast(u32) byte << 16` shifts before widening.

### Fixes

- `#complete` switches report a missing enum case.
- A struct member with an undefined type is an error.
- Fuzzing found crashes and hangs (deep nesting, runaway recursion); they are fixed.
- Alignment, `cast(bool)`, `push_allocator` and pointer arithmetic types are corrected.
- `jaic run file.jai -- args` passes arguments to the program.
- `jaic --timings` prints time per compile phase, and `-plug Tracy` loads a metaprogram plugin.
- The standalone playground UI is gone; use the hosted playground at https://matteopolak.com/playground/jacket.

## [0.1.0] - 2026-10-05

### Highlights

- `jaic` type-checks, runs and builds native executables.
- Compile-time `#run` and metaprograms work, including calls into native libraries.
- A standard library covering `Basic`, `String`, `File`, `Thread`, `Math`, `Simp`, `GetRect` and more.
- A language server with diagnostics, hover, completion and go to definition, and a browser playground.
- Real projects check, run or build, including Focus and jaison.

### Downloads

| Archive | Platform |
| --- | --- |
| `jaic-macos-arm64.tar.gz` | macOS (Apple silicon) |
| `jaic-linux-x64.tar.gz` | Linux x86-64 |
| `jaic-windows-x64.zip` | Windows x64 (no native builds yet) |

Unpack and run `jaic`; it finds `stdlib/` beside itself. Native builds use the system linker (Xcode's command line tools on macOS, `cc` on Linux).

### Known limitations

- No native Windows executables yet.
- No native debug information.
- `#asm` lacks string operations, division, x87 and mask registers.
