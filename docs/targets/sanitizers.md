# Sanitizers

`-sanitize address,undefined` builds a program with LLVM's AddressSanitizer and the undefined behaviour checks that work on LLVM IR (chiefly out-of-bounds accesses), and links the matching runtime. It finds ordinary memory errors, and also code generation mistakes that happen to run correctly, such as a wrong layout or an argument written past the end of a temporary. This program reads an array it has freed:

```jai fragment
#import "Basic";

main :: () {
    numbers := NewArray(4, int);
    array_free(numbers);
    print("%\n", numbers[0]);
}
```

```sh
jacket run uaf.jai -sanitize address
```

It stops at the read, with a report that begins like this and goes on to say where the memory was freed and allocated:

```text
==22343==ERROR: AddressSanitizer: heap-use-after-free on address 0x7c1217fe0040 ...
READ of size 8 at 0x7c1217fe0040 thread T0
    ...
    #5 0x55be6459a7ed in main uaf.jai:6:5
```

`-sanitize` takes `address`, `undefined`, `fuzzer` or a list of them. `fuzzer` links libFuzzer, for a program that starts the engine itself, as [`Extensions/Fuzz`](../extensions/fuzz.md) does. The sanitizers read `ASAN_OPTIONS` and `UBSAN_OPTIONS` when the program runs. On Linux, AddressSanitizer also reports memory still allocated at exit, including what window, graphics and audio libraries keep; `ASAN_OPTIONS=detect_leaks=0` leaves only the errors made while the program runs.

A sanitized build is linked by `clang`, and the runtimes are compiler-rt's, both of which have to come from the same LLVM release as jacket's code generator. On Debian and Ubuntu the runtimes are in `libclang-rt-23-dev`, and `JAIC_LINKER` names a `clang` that jacket doesn't find itself.

jacket's own CI builds its test programs and the standard library's tests with both sanitizers on Linux and macOS, unoptimized and with `-O2`: without optimization every value stays in memory, where AddressSanitizer sees each access, and optimization is where undefined behaviour gets acted on. `tools/differential/jaic_sweep.py --sanitize address,undefined` runs the same sweep by hand. AddressSanitizer roughly doubles the memory a test takes, so keep `--jobs` low on a small machine.
