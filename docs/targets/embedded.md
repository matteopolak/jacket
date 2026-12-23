# Embedded and freestanding targets

A freestanding target has no operating system under it, so there is no libc, no threads and nothing that calls `main`. Your program supplies the code that runs on reset, and a board module supplies what is specific to the hardware: the memory map, a console and a heap. In Jai terms `OS` is `.NONE`, and the triple is something like `aarch64-none-elf`.

> [!WARNING]
> These targets and their APIs are experimental and may change in any release.

| Target | Triple | Pointers |
| --- | --- | --- |
| AArch64 | `aarch64-none-elf` | 8 bytes |
| Cortex-M4F | `thumbv7em-none-eabihf` | 4 bytes |
| Cortex-M33 | `thumbv8m.main-none-eabihf` | 4 bytes |
| AVR ([below](#avr-arduino-uno)) | `avr-none-elf` | 2 bytes |

[Extensions/Embedded](../extensions/embedded.md) has the boards and the rest of the runtime, and [Other targets](../book/other-targets.md#bare-metal) walks through a first program.

## Tools

A freestanding build links with `ld.lld` and needs compiler-rt's builtins for the chip, which hold the operations it has no instruction for, such as 64-bit division. An embedded GNU toolchain has them; without one, `jacket toolchain add <triple>` builds them with LLVM's `clang`. To run a program without hardware you also need QEMU, which Debian and Ubuntu split between `qemu-system-arm` and, for AVR, `qemu-system-misc`.

`JAIC_LINKER` or `-linker` names the `ld.lld` to use, which otherwise is the one next to jacket's LLVM, an LLD install or the one on `PATH`. `JAIC_COMPILER_RT` or `-compiler_rt` names the builtins archive.

## Running on an emulated board

With a board module and a `jai_start` procedure in the program, as in the book, this is all it takes:

```sh
jacket toolchain add thumbv7em-none-eabihf
jacket run hello.jai --target Mps2_An386
```

`jacket run` builds the image and starts it in QEMU. What the program prints arrives through semihosting, returning from `main` ends the emulator with status 0, and a failed assert prints where it failed and ends it with 1.

## A build program

A metaprogram of your own configures the workspace with the board and lets `Extensions/Embedded` write the linker script from the board's memory map:

```jai fragment
#import "Compiler";
Board :: #import "Extensions/Embedded/Boards/Qemu_Virt_Aarch64";
Embedded :: #import "Extensions/Embedded";

#run {
    set_build_options_dc(.{ do_output = false });
    w := compiler_create_workspace("qemu-virt");
    options := get_build_options(w);
    options.output_executable_name = "prog.elf";
    Board.configure(*options);
    Embedded.link_for(*options, Board.memory_map);
    set_build_options(options, w);
    add_build_file("prog.jai", w);
}
```

The image can then be started by hand, here on QEMU's `virt` machine:

```sh
jaic build.jai
qemu-system-aarch64 -M virt -cpu cortex-a53 -nographic -nic none \
    -semihosting-config enable=on,target=native -kernel prog.elf
```

The Cortex-M boards take the same semihosting options under `qemu-system-arm`, with `-M mps2-an386 -cpu cortex-m4` or `-M mps2-an505 -cpu cortex-m33`. For a board that has none of this, start from the `Build_Options` the module sets: `os_target`, `cpu_target`, `llvm_options.target_system_triple`, `runtime_support_definitions` and `additional_linker_arguments`.

## AVR (Arduino Uno)

`Extensions/Embedded/Boards/Arduino_Uno` targets the ATmega328P, which has 32 KiB of flash, 2 KiB of RAM and 2-byte pointers. A program for it looks like any board program:

```jai fragment
#import "Basic";
Board :: #import "Extensions/Embedded/Boards/Arduino_Uno";

main :: () { print("hello from an AVR\n"); }

#program_export "jai_start"
reset :: () #c_call #no_context { Board.start(main); }
```

```sh
jaic -exe app app.jai +Extensions/Embedded/Boards/Arduino_Uno
qemu-system-avr -M uno -bios app -nographic -serial stdio -monitor none
```

The board plugin goes after the source file, and any compiler flags before it, since what follows the plugin's name is the board's. QEMU keeps running after the program has finished, so stop it with Ctrl+C. The Windows `jaic` can't build for AVR, because its LLVM has no AVR backend.

The chip differs from the other boards in ways a program can feel:

- Flash and RAM are separate address spaces, and ordinary loads can't read flash. Constants are copied to RAM at reset, so they cost RAM.
- A procedure pointer holds a word address in flash. The compiler converts to and from plain pointers for you.
- The board optimizes for size, because an unoptimized image doesn't fit. It also turns off stack traces, whose text would sit in RAM, and null checks, since RAM starts at address 0x100 and no low address is unmapped. Temporary storage is 64 bytes.
- `print` of a plain string writes it directly. With values to format it links the formatter, which doesn't fit in the flash together with the rest of `Basic`.
- `init_runtime` leaves `context_info` empty, because describing `Context` would link about 17 KB of type information. Call `describe_context()` after it if something needs that, such as `Remap_Context`.
- The builtins come from `avr-gcc`'s `libgcc.a` if it's installed and otherwise from `jacket toolchain add avr-none-elf`, which builds them for the ATmega328P; other AVR cores are rejected when linking.
