# Machine code

`#asm` (bswap, popcnt, lzcnt and a 128-bit multiply), a plain path for other CPUs, and the 128-bit `float128`.

## Map

- [main.jai](main.jai): Calls the section.
- [machine.jai](machine.jai): The assembly blocks and the float128 comparison.

## Things to try

- Change the value `bswap` reverses.
