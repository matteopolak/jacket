# Targets and platforms

Targets, cross-compilation and platform selection.

## Target architectures

Jai can produce x64 machine code directly, or it can generate LLVM IR that LLVM then compiles. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:11:48]

Jai targets 64-bit systems only, and 32-bit support is not available. [@raphael-luba-2026-05-14-artisan-hand-crafts-js-html-slop, 3:12:43]

The compiler itself runs on Linux. [@jblow-stream-2020-06-22-metaprogramming-further-work-command-line, 2:02:16]

## Selecting a target

A workspace becomes a cross-compiling workspace when `options.cpu_target` is set to `.CUSTOM`. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 0:51:39]

```jai
options.cpu_target = .CUSTOM;
```

Choosing a custom CPU target keeps the operating-system target on its current value unless that target is set explicitly. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:25:16]

WASM is accepted as an operating-system target while the CPU target is custom. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:30:23]

When the CPU target alone changes on macOS, the compiler still takes the macOS branches of OS-dependent code. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:53:00]

## Cross-compilation

Host compile-time code and target runtime code are kept apart when the target CPU or operating system differs from the host, and so are the user-level libraries each uses. [@jblow-2024-09-16-compiler-q-september-2024, 0:05:34]

Metaprogram code and main-program code may each import a version of a library built for a different architecture, and those versions can differ in size or definition. [@jblow-stream-2019-09-04-full-stack-parser-combinators-websockets, 5:33:34]

Compiling for a target unlike the current CPU or operating system yields a target workspace paired with a host shadow workspace. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:14:01]

Metaprograms that build for several targets get one target workspace and one matching host workspace per target. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:32:02]

Some operations cannot run in a target workspace: certain runs are carried out in the host shadow workspace, and their results are placed into the target workspace. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:14:58]

Host workspaces are isolated from one another, so a `run host` in one workspace has no side effects in another. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 4:32:15]

## Platform-specific declarations

A `Simple_Package` source requires a little-endian target by asserting `TARGET_IS_LITTLE_ENDIAN`. [@jblow-2022-01-18-game-engine-programming-simple-package-format, 2:11:29]

```jai
#assert(TARGET_IS_LITTLE_ENDIAN);
```

A Windows module asserts that `OS` equals `.WINDOWS`. [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 0:42:02]

```jai
#assert(OS == .WINDOWS);
```

An `OS specific` struct size can be defined as the larger of the Windows and Linux struct sizes. [@jblow-stream-2019-01-29-game-engine-programming-undo-optimization-saving, 0:24:12]

## Linux

On Linux, a compiler crash or failed assertion causes the compiler to break into a debugger it detects, and it does not print a stack trace of its own. [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:39:08]

Key codes from USB keyboard hardware can be read in user space on Linux. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 2:54:02]

On Linux, keyboard mapping polls key state continuously, so `set key` does nothing in practice and is kept for API symmetry. [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 2:18:11]

## Windows

A Windows executable usually needs `kernel32.lib` to be linked, except when the program issues system calls directly. [@jblow-stream-2018-08-28-compiler-programming-jon-blow-plays-dead, 0:25:58]

### Keyboard input

A scan code names a pressed key regardless of the active layout, whereas the character a key produces depends on the layout. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:05:01]

On Windows, the key name is absent for some keyboard layouts. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 3:29:46]

On Windows, keypad 4 and the left arrow can share a scan code. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 4:02:22]

With Num Lock off, the keypad arrows report the same key information as the regular arrows on Windows. [@valigo-2025-01-18-jai-game-tools-programming-windows-edition, 2:53:08]

Remapping keys on Windows depends on a call to the key mapping hook, and remapping fails without that call. [@valigo-2025-01-19-jai-game-tools-programming-windows-taskbar, 2:18:09]

### Window procedures

On Windows, the window class names the procedure that processes input, and a window receives these events only when it is created with that procedure. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 3:13:43]

A window procedure may drop `WM_SETCURSOR` messages, which stops the cursor from flickering in immediate mode. [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 1:58:34]

The flag `windows_ignore_setcursor_messages` is declared as follows. [@jblow-stream-2022-02-11-dangerous-nights-crew-florida-edition, 1:58:34]

```jai
windows_ignore_setcursor_messages := false;
```

## OpenGL

`GL_Config` stores its platform in a member of type `GL_Platform`. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:50:55]

```jai
GL_Config :: struct { platform: GL_Platform; }
```

In `GL_Config`, OpenGL ES is a client API choice, not a platform choice. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 1:50:55]

Since the platform enum lacks a `none` member, OpenGL code must name an OS platform. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:57:31]

On Linux, the bundled OpenGL modules link `libgl` and `libglx` together. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:15:32]

On Linux, the bundled OpenGL modules bring in X11 dependencies that Wayland applications do not need. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:14:36] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 2:15:52]

## WebAssembly

WASM32 is not supported, and only WASM64 is. [@tsoding-daily-2025-01-18-jai-situation-insane, 0:03:31]

Building for WASM requires memory 64 support to be enabled. [@tsoding-daily-2025-01-18-jai-situation-insane, 0:03:41]

Struct arguments in WASM builds follow the System V ABI, whatever platform the compile runs on. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation-jfadhzhge8, 0:32:03]

The WASM plugin inspects compiled procedures with a metaprogram and removes the body of every procedure that contains an assembly block. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 1:34:40]

The WASM plugin runs `wasm-ld` as an external command when the compiler reaches the `.READY_FOR_CUSTOM_LINK_COMMAND` phase. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 3:13:10] [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 0:31:24]

## iOS

Compiling for iOS is not prevented by the compiler, though some modules might not be ready for it. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:52:02]

A procedure written in Jai and taking one `int` can be exposed from a compiled iOS library and invoked by an iOS application. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 0:48:29]
