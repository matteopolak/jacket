# Changing Embedded

Notes for changing the code behind [Embedded](../../../extensions/embedded.md).

- **A new board.** Add `Boards/<Name>/module.jai` with:
  - a `memory_map`,
  - a `configure` for the host,
  - a `get_plugin` that returns `Embedded.board_plugin("<import path>", configure)`,
  - a `start` for the target that calls `Embedded.start_semihosted` (or your own startup),
  - string constants `triple` (which `configure` uses) and `runner` (the emulator command, with `{exe}` and `{args}`).

  Then add its module to `BOARD_SOURCES` in `crates/jacket/src/target.rs`. A board that uses another CPU needs that CPU's compiler support first.
- **A Cortex-M board** needs only its memory map and triple. `cortex-m.jai` has the vector table (stack top, reset, and a fault handler that exits with status 1), the reset code that enables the FPU and calls `jai_start`, and the semihosting trap (`bkpt 0xab`). The core boots from address 0, so the memory map's `flash` region must be there.
- **Semihosting** (`semihosting.jai`: console, exit, command line) is shared by the boards that use it. A board with a UART sets its own `set_console_hook`.
- **A new CPU's hints** go under `#if CPU == ...` in `intrinsics.jai`.
- **A new output format** needs a flag in `Output_Formats` and a branch in `write_binary`.
