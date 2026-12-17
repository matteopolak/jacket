#import "Basic";

increase_balance :: (amount: s64) #expand {
    `balance += amount;
}

main :: () {
    balance := 6;

    increase_balance(7);
    #insert "balance *= 2;";
    assert(balance == 26, "expansion and inserted text resolve at the call site");
    print("ok\n");
}
// Cites: [@tsoding-daily-2025-07-19-jai-meta-programming-wild, 0:55:59], [@valigo-2026-05-19-world-not-ready-jai, 0:08:48]
