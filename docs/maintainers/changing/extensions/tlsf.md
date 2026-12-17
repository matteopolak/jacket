# Changing Tlsf

Notes for changing the code behind [Tlsf](../../../extensions/tlsf.md).

- Size classes: `SECOND_LEVEL_LOG2`, `SMALL_LIMIT`, `FIRST_LEVEL_SHIFT` and `FIRST_LEVELS` in `module.jai`. `FIRST_LEVELS` must stay 32 (a `u32` bitmap). `MAX_BLOCK` follows from it (256 GiB).
- Header layout: `Block`. A free block's payload holds the free-list links, so `MIN_BLOCK` must stay at least 32.
- Any change should keep `check` passing in `tests/tlsf.jai`, which runs 20,000 random operations.
