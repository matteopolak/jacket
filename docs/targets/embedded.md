# Embedded and freestanding targets

A freestanding target has no operating system: `Operating_System_Tag.NONE`, a triple such as `aarch64-none-elf`, no libc, no threads and no system entry point. The program supplies its own reset code, and the board supplies memory, console and heap.

> [!WARNING]
> Experimental: these targets and their APIs may change in any release.

`aarch64-none-elf` and the Cortex-M triples `thumbv7em-none-eabihf` (Cortex-M4F) and `thumbv8m.main-none-eabihf` (Cortex-M33) build. The Cortex-M targets have 4-byte pointers, Thumb-2 code and the hard-float AAPCS. `avr-none-elf` has 2-byte pointers ([AVR](#avr-arduino-uno)). The boards and the `Extensions/Embedded` API are in [Embedded](../extensions/embedded.md); a walkthrough is in [other targets](../book/other-targets.md).

## Running without a board

`crates/jaic-cli/tests/freestanding` has a hand-written program: `start.S` sets the stack and calls Jai, and the program exits through the semihosting `SYS_EXIT_EXTENDED` call, which QEMU turns into its own exit code.

```sh
jaic build.jai    # writes prog.elf
qemu-system-aarch64 -M virt -cpu cortex-a53 -nographic -nic none \
    -semihosting-config enable=on,target=native -kernel prog.elf
```

The Cortex-M boards run under `qemu-system-arm` (`-M mps2-an386 -cpu cortex-m4`, `-M mps2-an505 -cpu cortex-m33`) with the same semihosting options. With boards, use `jacket run --target <board>` ([targets](../tools/jacket.md#targets)).

## Options and environment variables

- `JAIC_LINKER`, `-linker`: the `ld.lld` to use. Default: next to the build's LLVM, an LLD install, then `PATH`.
- `JAIC_COMPILER_RT`, `-compiler_rt`: the builtins archive (one file).
- `os_target`, `cpu_target`, `llvm_options.target_system_triple`, `runtime_support_definitions` and `additional_linker_arguments` in `Build_Options`.

## Tools needed

`ld.lld`, compiler-rt builtins for the target ([toolchain discovery](toolchain-discovery.md)), and for the tests `clang`, `qemu-system-aarch64` and `qemu-system-arm`.

## AVR (Arduino Uno)

`Extensions/Embedded/Boards/Arduino_Uno` builds for `avr-none-elf` (ATmega328P: 32 KiB of flash, 2 KiB of RAM, 2-byte pointers). Compiler flags go before the source, because a board's arguments follow its name:

```sh
jaic -exe app app.jai +Extensions/Embedded/Boards/Arduino_Uno
qemu-system-avr -M uno -bios app -nographic -serial stdio -monitor none
```

The qemu tests in `crates/jaic-cli/tests/avr.rs` run it, and a program that calls through `#c_call` and Jai procedure pointers.

How it differs from the other boards:

- **Memory.** Flash and RAM are separate address spaces, so ordinary loads cannot read flash. `.data` and `.rodata` live in RAM, and the reset code in `Extensions/Embedded/avr.jai` copies them from flash with `lpm`. Constant data therefore costs RAM; keep it small.
- **Code pointers** are word addresses in flash (address space 1). The compiler casts them to and from plain pointers and casts the callee back before an indirect call.
- **Linking.** The linker script places flash at 0 and RAM at `0x800100`, and lld truncates addresses to 16 bits. `ld.lld` needs no `-m` for AVR. The Windows `jaic` cannot build for AVR: the LLVM it links has no AVR backend.
- **Builtins.** `__mulsi3` and `abort` come from `avr.jai`. The rest of compiler-rt comes from `avr-gcc`'s `libgcc.a`, else `jacket toolchain add avr-none-elf`, built for `atmega328p` (other AVR cores are rejected at link time). A `JAIC_COMPILER_RT` path that does not exist is an error that says so.
- **Build options.** The board sets `set_optimization(.OPTIMIZED_SMALL)` (an unoptimized image keeps compile-time scratch buffers and does not fit), `stack_trace = false` (trace text is RAM), `null_pointer_check = .OFF` (RAM starts at data address 0x100, so no low address is unmapped) and a 64-byte temporary storage.
- **Size.** A `String_Builder` is 256 bytes where pointers are 2 bytes wide (4 KiB elsewhere). `print` with no `%` and no values writes the text directly, so none of the formatter is linked; a `print` with values pulls in the formatter, which does not fit 32 KiB of flash with the rest of `Basic`. `init_runtime` leaves `context_info` empty, because describing `Context` links about 17 KB of type information. Call `describe_context()` after `init_runtime()` when something needs it, such as `Remap_Context`.
- **C ABI.** The runtime's `memset`, `memcmp` and `bcmp` take `int` and `size_t` at the target's width (16 bits on AVR), as LLVM's calls pass them.
- **Compile time.** The interpreter runs the program's own layout in a 48 KiB window, and the compile-time buffers shrink to fit, so `-check` works. Compile-time code does not run at host width with values relaid out when they reach the program; a narrow target always runs it in its own layout inside the window ([targets](../maintainers/compiler/targets.md)).

Required tools: `ld.lld` built with AVR support, the compiler-rt archive, and `qemu-system-avr` (Debian `qemu-system-misc`) to run it. Without a tool the tests skip with its install note; under `CI` they fail.
