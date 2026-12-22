# Embedded

`Extensions/Embedded` is what a program with no operating system (`os_target = .NONE`) needs: a start-up runtime, memory maps and linker scripts, volatile access, the section and interrupt notes, CPU hints, flash image formats and boards. [Embedded and freestanding targets](../targets/embedded.md) covers the target itself.

> [!WARNING]
> Experimental: this module's API may change in any release.

## A program on a board

A board under `Extensions/Embedded/Boards/<Name>` holds a memory map and startup code. This is a whole program for QEMU's AArch64 `virt` machine, the program first:

```jai fragment
#import "Basic";
Board :: #import "Extensions/Embedded/Boards/Qemu_Virt_Aarch64";

main :: () {
    array: [..] int;
    for 1..50 array_add(*array, it * it);
    print("hello from % cells, last %\n", array.count, array[49]);
}

#program_export "jai_start"
reset :: () #c_call #no_context {
    Board.start(main);
}
```

and the build program that compiles it, as `build.jai` beside `prog.jai`:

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

```sh
jacket toolchain add aarch64-none-elf     # once: the compiler-rt builtins
jaic build.jai
qemu-system-aarch64 -M virt -cpu cortex-a53 -nographic -semihosting -kernel prog.elf
```

```text
hello from 50 cells, last 2500
```

`configure(*options)` sets the target and runtime and `link_for` writes the linker script, which the board's plugin adds to the link line and writes at `PRE_WRITE_EXECUTABLE`, so `jaic -check` writes none. The program exports `jai_start`, which the board's reset code calls, and `start(program)` sets up the runtime, a heap, a semihosting console and a panic handler, runs `program` and exits with status 0, or 1 on a panic.

| Board | Core | Runs on |
| --- | --- | --- |
| `Arduino_Uno` | ATmega328P, 8-bit AVR | `qemu-system-avr -M uno` |
| `Qemu_Virt_Aarch64` | Cortex-A53, AArch64 | `qemu-system-aarch64 -M virt` |
| `Mps2_An386` | Cortex-M4F, Thumb-2 | `qemu-system-arm -M mps2-an386 -cpu cortex-m4` |
| `Mps2_An505` | Cortex-M33 (secure state), Thumb-2 | `qemu-system-arm -M mps2-an505 -cpu cortex-m33` |

## The runtime

Part of the module runs on the target (`OS == .NONE`), part in the metaprogram on the host:

| Where | Items |
| --- | --- |
| Target | `init_runtime`, `static_context`, `set_console_hook`, `set_panic_hook`, `set_exit_hook`, `exit`, `set_arguments`, `arguments`, `Heap`, `make_heap`, `heap_allocator` |
| Host | `Memory_Map`, `linker_script`, `link_for`, `write_binary` |
| Both | `volatile_load`, `volatile_store`, the barriers and hints |

Without a board you start it yourself. `init_runtime()` copies `.data` from its load address, zeroes `.bss` and sets up a static `Context` with `TEMPORARY_STORAGE_SIZE` bytes of temporary storage, so call it first from the reset handler, and `static_context()` returns that context for `push_context`:

```jai fragment
reset :: () #c_call #no_context {
    init_runtime();
    set_console_hook(uart_write);
    push_context static_context().* { main(); }
}
```

`set_console_hook` receives whatever `print` and `write_string` write, which is dropped without one. `set_exit_hook` sets what `exit(status)` does (a board ends the run through semihosting) and `set_arguments` the command line `arguments()` returns, which [`Testing`](testing.md) reads on a board. `set_panic_hook` runs when a check or assert fails or the default allocator is used, and mustn't return; without one the reason goes to the console and the program halts. The default allocator has no heap and panics, so give the context one: `heap_allocator(*heap)` over `make_heap()` hands out the RAM between `.bss` and the stack in order, never reusing it except that freeing or resizing the newest block gives its space back.

## Memory maps

`Memory_Map` has `ram`, `flash` (empty to run from RAM), `stack_size` (8 KiB) and `entry` (`_start`). `link_for` writes `<executable>.ld`, or the `script_path` you pass, and adds `-T` to `additional_linker_arguments`, and `linker_script(map)` returns the text. The script puts `.vector_table`, `.text` and `.rodata` in flash (or RAM) and `.data` and `.bss` in RAM, defines `__data_start`, `__data_end`, `__data_load`, `__bss_start`, `__bss_end`, `__heap_start`, `__heap_end` and `__stack_top`, and keeps `.vector_table` though no code names it.

## Notes and builtins

`@Section(".name")` after a variable or procedure puts it in that linker section (`table: [4] u32 = .[1, 2, 3, 4]; @Section(".vector_table")`), and a variable with a section is always kept since the script uses it. `@Module_Asm` after a constant string adds it to the module's assembly once however often it's referenced, which board reset code and the semihosting call use since there's no `#asm` for AArch64. `@Interrupt` marks a procedure as entered by hardware; it must be `#c_call #no_context` with no parameters or results or the compile fails (`interrupt-signature`), though on AArch64 the note is only checked because the vector stub saves the registers.

`volatile_load(p)` and `volatile_store(p, v)` read and write a 1, 2, 4 or 8 byte scalar exactly once, in order with other volatile accesses, and at compile time the address must be ordinary memory, a device register being an error. AArch64 and 32-bit ARM have `wait_for_interrupt`, `wait_for_event`, `send_event`, `data_sync_barrier`, `data_memory_barrier` and `instruction_barrier`. Freestanding code is compiled with `+strict-align`, since an unaligned access faults with the MMU off, and a board that enables it can pass `-strict-align` in `llvm_options.target_system_features`.

## Flash images

`write_binary(elf_path, base, .BIN | .HEX | .UF2, uf2_family = 0)` reads the loadable segments of a little-endian ELF32 or ELF64 file at their load addresses and writes `base.bin`, `base.hex` or `base.uf2`, without `objcopy`. BIN is the bytes from the lowest address with gaps zeroed, HEX is Intel HEX with a start address record and UF2 is 256-byte blocks, `uf2_family` setting the family id flag. `elf_segments`, `binary_image`, `intel_hex` and `uf2_image` are the pieces.

The module needs `ld.lld`, the target's compiler-rt for builtins such as 64-bit division, and for its tests `clang`, `qemu-system-aarch64` and `qemu-system-arm`.
