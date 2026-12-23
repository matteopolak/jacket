# Intrinsics and assembly extensions

Inline `#asm` for arm64, and how `jaic` runs an assembly block.

Extends [Intrinsics, atomics and assembly](../foreign/intrinsics.md).

## arm64 blocks

`#asm ARM64 { }` holds arm64 instructions under Arm's names, destination first. Features follow with commas: `NEON`, `CRC32`, `AES`, `PMULL`, `SHA1`, `SHA256`, `SHA512`, `SHA3` and `LSE`. A block built for another CPU is an error, so put it in `#if CPU == .ARM64`.

```jai fragment
sum4 :: (a: *u32, b: *u32, out: *u32) {
    #if CPU == .ARM64 {
        #asm ARM64 {
            ldr.q x:, [a];
            ldr.q y:, [b];
            add.4s z:, x, y;
            str.q z, [out];
        }
    } else {
        for 0..3  out[it] = a[it] + b[it];
    }
}
```

- A general register is `.x`, 64 bits, or `.w`, 32 bits. A variable of 4 bytes or fewer makes the line `.w`.
- A vector instruction takes an arrangement (`.8b`, `.16b`, `.4h`, `.8h`, `.2s`, `.4s`, `.1d`, `.2d`), and a scalar one a size (`.b`, `.h`, `.s`, `.d`, `.q`).
- A shifted register is written `add d, n, m, lsl 3`, and a condition is the last operand: `csel d, a, b, hs`.
- An address is `[base]`, `[base + offset]` or `[base + index*8]`, the scale matching the size of the access.
- The flags, variables and computed operands behave as in an x86 block. `===` is not accepted.
- `yield`, `isb`, `dmb ish`, `dsb sy` and `prfm pldl1keep, [p]` are hints and barriers; system registers and system calls are not instructions of a block.

## x64 blocks

`jaic` checks the target only for blocks that are in the compiled program. A procedure that only compile-time code calls, and a block under a false `#if`, build for any CPU; compile-time code computes the instructions itself.

- Compiled code holds the instructions as written. The feature list checks what the block may name and changes nothing else.
- A block's flags start unset: reading one that no earlier instruction of the block set is an error.
- A variable is loaded into a register when the block starts and stored back when it ends. A pointer to a variable the block names still reads the value from before the block, and two names for one place (`s.x` and `p.x` with `p = *s`) are two registers: the last one stored wins.
- The address of an operand such as `a[i]` or `p.x` is computed before the block. Naming one after the block has changed `i` or `p` is an error: compute the address first, or split the block.
- `bswap.w`, which the processor lacks, is `ror.w x, 8`: it swaps the two bytes and writes the carry and overflow flags as that rotate does.
- A block can name no more variables than there are registers. The exception is a 64-bit variable the block only reads with `mov`, which may stay in memory when registers run out.
- An array or union variable the size of a vector register is that register where the instruction takes one, and memory at its address elsewhere.
- `movd` between two vector registers, as between two floating-point variables, copies the low 32 bits and clears the rest.
- A line without a size suffix or a variable to size it is 8 bytes, or the size the instruction has (`stmxcsr [p]`).
- `rcpps`, `rsqrtps` and their scalar forms are the processor's estimates in compiled code, so their last bits differ between processors.
- `div` and `idiv` by zero, or with a quotient that does not fit, stop the program.
- A `syscall` argument is a register pinned to `di`, `si`, `d`, `10`, `8` or `9`.
- `!`, `!n`, `!d`, `!u` and `!z` after the source of a conversion set the rounding of that instruction, between registers, 512 bits wide or scalar.
