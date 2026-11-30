#import "Basic";

// Counts the primes below `limit` with a sieve.
count_primes :: (limit: int) -> int {
    composite := NewArray(limit, bool);
    defer array_free(composite);

    count := 0;
    for n: 2..limit - 1 {
        if composite[n] continue;
        count += 1;
        for multiple: n * n..limit - 1 {
            if multiple % n == 0 composite[multiple] = true;
        }
    }
    return count;
}

main :: () {
    print("% primes below 20000\n", count_primes(20_000));
}
