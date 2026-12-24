// Close to the machine: inline x64 assembly with #asm, and the 128-bit float.

demo_machine :: () {
    // `#asm` is x86-64 only, so a program for another CPU needs a plain path next to each
    // block. Both paths print the same, and the block also runs at compile time on any machine.
    word: u64 = 0x0123_4567_89ab_cdef;

    #if CPU == .X64 {
        #asm {
            mov swapped:, word;
            bswap swapped;
            mov word, swapped;
        }
    } else {
        swapped: u64;
        for 0..7 swapped = swapped << 8 | ((word >> cast(u64) (it * 8)) & 0xff);
        word = swapped;
    }

    print("bswap reverses the bytes: 0x%\n", formatInt(word, base = 16));

    bits: u64 = 0b1011_0000_1111;
    ones, leading: u64;

    #if CPU == .X64 {
        #asm {
            popcnt ones, bits;
            lzcnt leading, bits;
        }
    } else {
        ones = cast(u64) bit_count(bits);
        leading = cast(u64) leading_zeros(bits);
    }

    print("0b% has % bits set and % leading zeros\n", formatInt(bits, base = 2), ones, leading);

    // `mul` gives the full 128-bit product in two registers: high and low.
    high: u64;
    low: u64 = 0xffff_ffff_ffff_ffff;
    three: u64 = 3;

    #if CPU == .X64 {
        #asm { mul high, low, three; }
    } else {
        product := cast(u128) low * cast(u128) three;
        high = cast(u64) (product >> 64);
        low = cast,trunc(u64) product;
    }

    print("(2^64 - 1) * 3 = % * 2^64 + %\n", high, low);

    // float128 is IEEE binary128: a 113-bit mantissa, in software where the
    // machine has no 128-bit float instructions (WebAssembly among them).
    print("float128 is % bytes\n", size_of(float128));
    print("  sqrt(2) as float64:  ");
    print_digits(square_root(cast(float64) 2), 34);
    print("  sqrt(2) as float128: ");
    print_digits(square_root(cast(float128) 2), 34);
    print("  the true value:      1.414213562373095048801688724209698\n");
}

// Newton's method, for any float type.
square_root :: (x: $T) -> T {
    guess := x;
    for 1..60 guess = (guess + x / guess) / 2;
    return guess;
}

// Prints a number in [1, 10) digit by digit, beyond what `print` shows.
print_digits :: (x: $T, count: int) {
    whole := cast(int) x;

    print("%.", whole);
    rest := x - cast(T) whole;

    for 1..count - 1 {
        rest *= 10;
        digit := cast(int) rest;
        print("%", digit);
        rest -= cast(T) digit;
    }

    print("\n");
}
