// The constants of SHA-2 are defined by FIPS 180-4 as fractional parts of square and cube roots of the first primes. They
// are computed here, at compile time, with exact integer arithmetic; the published test vectors are what checks them.

#scope_module

// The first 80 primes.
FIRST_PRIMES :: #run first_primes();

// Initial hash values of SHA-512: the first 64 bits of the fractional parts of the square roots of the first 8 primes.
SHA512_START: [8] u64 : #run root_table(0, 8, 2);

// Initial hash values of SHA-384: the same, for the 9th to 16th primes.
SHA384_START: [8] u64 : #run root_table(8, 8, 2);

// Round constants of SHA-512: the first 64 bits of the fractional parts of the cube roots of the first 80 primes.
SHA512_ROUNDS: [80] u64 : #run root_table(0, 80, 3);

// SHA-256 uses the top 32 bits of the SHA-512 values, and SHA-224 the low 32 bits of SHA-384's.
SHA256_START: [8] u32 : #run narrow(SHA512_START, true);
SHA224_START: [8] u32 : #run narrow(SHA384_START, false);
SHA256_ROUNDS: [64] u32 : #run narrow_rounds();

// Initial hash values of SHA-512/256, as FIPS 180-4 section 5.3.6.2 lists them.
SHA512_256_START: [8] u64 : .[
    0x22312194FC2BF72C, 0x9F555FA3C84C64C2, 0x2393B86B6F53B151, 0x963877195940EABD,
    0x96283EE2A88EFFE3, 0xBE5E1E2553863992, 0x2B0199FC2C85B8AA, 0x0EB72DDC81C52CA2
];

first_primes :: () -> [80] s64 {
    primes: [80] s64;
    found := 0;
    candidate := 2;

    while found < 80 {
        prime := true;
        divisor := 2;

        while divisor * divisor <= candidate {
            if candidate % divisor == 0 {
                prime = false;
                break;
            }

            divisor += 1;
        }

        if prime {
            primes[found] = candidate;
            found += 1;
        }

        candidate += 1;
    }

    return primes;
}

// 256-bit unsigned integers as eight 32-bit limbs, lowest first; enough for the cube of a 67-bit root.
Big :: [8] u32;

// The product, without what does not fit in eight limbs. Only the lowest `a_length` limbs of `a` and `b_length` of `b` are
// multiplied: the numbers here have three to six that are not zero.
big_multiply :: (a: Big, a_length: int, b: Big, b_length: int) -> Big {
    result: Big;
    i := 0;

    while i < a_length {
        carry: u64;
        j := 0;

        while j < b_length && i + j < 8 {
            value := cast(u64) result[i + j] + cast(u64) a[i] * cast(u64) b[j] + carry;

            result[i + j] = cast,trunc(u32) value;
            carry = value >> 32;
            j += 1;
        }

        // Nothing has reached the limb above the row yet.
        if i + b_length < 8 result[i + b_length] = cast,trunc(u32) carry;

        i += 1;
    }

    return result;
}

big_greater :: (a: Big, b: Big) -> bool {
    i := 7;

    while i >= 0 {
        if a[i] != b[i] return a[i] > b[i];

        i -= 1;
    }

    return false;
}

// The first 64 bits of the fractional part of the `degree`-th root of `prime`, which is `floor(root * 2^64)` without its
// integer part: the largest `r` with `r^degree <= prime * 2^(64 * degree)`, found one bit at a time.
root_fraction :: (prime: s64, degree: int) -> u64 {
    limit: Big;

    limit[2 * degree] = cast(u32) prime;

    root: Big;
    bit := 66;

    while bit >= 0 {
        root[bit / 32] |= cast(u32) 1 << (bit % 32);

        power := root;
        length := 3;

        // The root has three limbs, so each factor adds three to the power's.
        for 2..degree {
            power = big_multiply(power, length, root, 3);
            length += 3;
        }

        if big_greater(power, limit) root[bit / 32] &= ~(cast(u32) 1 << (bit % 32));

        bit -= 1;
    }

    return ((cast(u64) root[1]) << 32) | cast(u64) root[0];
}

root_table :: ($first: int, $count: int, $degree: int) -> [count] u64 {
    table: [count] u64;
    primes := first_primes();

    for 0..count - 1 table[it] = root_fraction(primes[first + it], degree);

    return table;
}

narrow :: (table: [8] u64, high: bool) -> [8] u32 {
    result: [8] u32;

    for 0..7 result[it] = ifx high then cast,trunc(u32) (table[it] >> 32) else cast,trunc(u32) table[it];

    return result;
}

narrow_rounds :: () -> [64] u32 {
    result: [64] u32;

    for 0..63 result[it] = cast,trunc(u32) (SHA512_ROUNDS[it] >> 32);

    return result;
}
