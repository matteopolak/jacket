# Changing Embedded and freestanding targets

Notes for changing the code behind [Embedded and freestanding targets](../../../targets/embedded.md).

## How a freestanding build works

- **Target.** `TargetOs::None` (`crates/jaic/src/target.rs`) maps to `OS == .NONE`. `-os none` selects it for checking, `-target aarch64-none-elf` or a workspace with `os_target = .NONE` and `cpu_target = .ARM64` builds it. `TargetCpu::Arm` with a `TargetAbi::CortexM` core is the Cortex-M family: the triple names the core (`cortex-m4`, `cortex-m33`) and LLVM schedules for it. Other CPUs are an error.
- **Metaprogram and target.** A target's pointers decide where compile-time code runs: a 32-bit target's runs in the interpreter's address window with the target's `OS` and `CPU`, so host-only code (a board's `configure`, the linker-script writer) cannot be compiled into it. A board therefore sets its triple on the workspace it builds (`llvm_options.target_system_triple`; the triple wins over `os_target` and `cpu_target`): `jaic app.jai +Extensions/Embedded/Boards/Mps2_An386`. `jacket --target <board>` does this. With `+Plugin`, `-target` names the program's target only: the plugins' metaprogram is compiled for the host either way (`crates/jaic-cli/src/run.rs`).
- **Linking.** `crates/jaic-native/src/freestanding.rs` runs `ld.lld` directly: `-static -nostdlib --gc-sections`, the objects, any static archives, the compiler-rt builtins, then `additional_linker_arguments`. One of those must be a linker script (`-T script.ld`); without it the build fails and says so. There is no C driver and no other linker to fall back to.
- **Libraries.** A `#library` or `#system_library` must be a static archive or object next to the declaring file (`start.a`, `libstart.a`, `start.o`). Anything else, `libc` included, is a link error naming it.
- **Builtins.** `libclang_rt.builtins` for the exact target (64-bit division, soft float, atomics outlines) comes from `JAIC_COMPILER_RT` (one archive), else `lib/clang/<version>/lib/<triple>/` or `lib/baremetal/` of an LLVM install, else `libgcc.a` of an installed `arm-none-eabi-gcc` or `avr-gcc`, else the cache `jacket toolchain add` fills (`crates/jaic-toolchain/src/builtins.rs`). An archive built for an OS is never used. Cortex-M builtins must be the soft-float ones (`libclang_rt.builtins-armv7em.a`): LLVM calls `__muldf3` and the like with the base calling convention, which the hard-float `armhf` archive does not follow. `jacket toolchain add` builds the right one. The Cortex-M runtime defines `abort` (it ends the run like a fault) because a GNU `libgcc.a` calls it. Every freestanding link takes them: when none is found, the build stops before `ld.lld` runs, and the error says how to get them (`jacket toolchain add TRIPLE`).
- **Runtime.** `Runtime_Support` has an `OS == .NONE` variant, `stdlib/Runtime_Support/freestanding.jai`; its hooks live in `stdlib/internal/freestanding-hooks`, which `Extensions/Embedded` sets:
  - `.AUTO` and `.ONLY_INIT` do not define a system entry point; `main` is called by your reset code.
  - There is no default heap. The default allocator panics with a message saying the board must set `context.allocator`.
  - `write_string` and `print` go through `console_hook`. With none set, output is dropped.
  - Failed asserts and checks write their detail to the console, then call `panic_hook`, then halt in a breakpoint loop.

## Adding boards and CPUs

- Another board: see [Embedded](../extensions/embedded.md).
- OS-only procedure on NONE: put it behind `#if OS != .NONE`, so calling it is a compile error naming it. Never add a stub that fails at run time.
- Another freestanding CPU or core: `Target::parse` (and `CortexM` for another Cortex-M), `emulation` in `jaic-native/src/freestanding.rs`, the LLVM CPU in `baseline_cpu` of `jaic-llvm/src/machine.rs`, and the compiler-rt file name in `toolchain/freestanding.rs`.
