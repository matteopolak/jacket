#import "Basic";

twice :: (call: Code) -> s64 #expand {
    r := #insert call;
    return r * 2;
}

fail :: (msg: string) -> s64 #expand {
    return twice(msg.count);
}

main :: () {
    if true {
        local :: (n: int) -> s64 #expand {
            return twice(n + base);
        }

        base := 10;

        assert(local(1) == 22);
    }

    assert(fail("abc") == 6);
    print("ok\n");
}
// Cites: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 1:01:31], [@wookash-podcast-2026-04-22-valigos-cursed-jai-macros, 0:24:04]
