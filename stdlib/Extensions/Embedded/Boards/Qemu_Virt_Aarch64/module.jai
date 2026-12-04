// QEMU's `virt` machine with an AArch64 core (`qemu-system-aarch64 -M virt`): 64 MiB of RAM at
// 0x4000_0000, and ARM semihosting for the console and the exit code, so it needs no device
// drivers and a run's exit status is the program's.
//
// ```jai,ignore
// // build.jai: the metaprogram, next to app.jai.
// #import "Compiler";
// Board :: #import "Extensions/Embedded/Boards/Qemu_Virt_Aarch64";
// Embedded :: #import "Extensions/Embedded";
//
// #run {
//     w := compiler_create_workspace("app");
//     options := get_build_options(w);
//     Board.configure(*options);
//     Embedded.link_for(*options, Board.memory_map);
//     set_build_options(options, w);
//     add_build_file("app.jai", w);
// }
// ```
//
// ```jai,ignore
// // app.jai: builds only for the board (`OS == .NONE`).
// #import "Basic";
// Board :: #import "Extensions/Embedded/Boards/Qemu_Virt_Aarch64";
//
// main :: () {
//     print("hello\n");
// }
//
// #program_export "jai_start"
// reset :: () #c_call #no_context {
//     Board.start(main);
// }
// ```
//
// Run the result with
//
// ```sh
// qemu-system-aarch64 -M virt -cpu cortex-a53 -nographic -nic none \
//     -semihosting-config enable=on,target=native -kernel app.elf
// ```
//
// The console goes to QEMU's standard output and the process exits with the program's status (a
// returning `main` is 0, a panic is 1).

// The target triple, and the command `jacket test --target` and `jacket run --target` use to
// run a program on this board. `{exe}` is the program and `{args}` the test arguments.
triple :: "aarch64-none-elf";
// The command that runs a built program in the emulator. `{exe}` is the executable and `{args}` the
// program arguments.
runner :: "qemu-system-aarch64 -M virt -cpu cortex-a53 -nographic -nic none -semihosting-config enable=on,target=native -kernel {exe} -append {args}";

Embedded :: #import "Extensions/Embedded";

// RAM is all there is: QEMU loads the ELF file's segments into it.
memory_map :: Embedded.Memory_Map.{
    ram = .{ 0x4000_0000, 0x400_0000 },
};

#if OS != .NONE {
    #import "Basic";
    #import "Compiler";

    // Makes the workspace build a freestanding AArch64 program for this board.
    configure :: (options: *Build_Options) {
        options.os_target = .NONE;
        options.cpu_target = .ARM64;
        options.llvm_options.target_system_triple = triple;
        options.runtime_support_definitions = .ONLY_INIT;
    }

    // `jaic app.jai +Extensions/Embedded/Boards/Qemu_Virt_Aarch64` builds the program for this
    // board without a metaprogram of its own: the plugin runs `configure` on the workspace.
    get_plugin :: () -> *Metaprogram_Plugin {
        return Embedded.board_plugin("Extensions/Embedded/Boards/Qemu_Virt_Aarch64", memory_map, configure);
    }
} else {
    Program :: Embedded.Program;

    // Runs `program` as the machine starts it: sets up the runtime, sends output and panics to
    // the semihosting console, runs the program, and exits with status 0. Call it from the
    // exported reset function.
    start :: (program: Program) #c_call #no_context {
        Embedded.start_semihosted(program);
    }

    // The code the machine starts in: EL1 with no stack and floating point trapped. It sets
    // both up and calls the program's `jai_start`. `semihost` is the ARM semihosting call.
    reset_code :: #string ASM
.section .text.boot, "ax"
.global _start
_start:
    mrs x0, cpacr_el1
    orr x0, x0, #(3 << 20)
    msr cpacr_el1, x0
    isb
    ldr x0, =__stack_top
    mov sp, x0
    bl  jai_start
1:  b   1b

.text
.global semihost
semihost:
    hlt #0xf000
    ret
ASM; @Module_Asm
}
