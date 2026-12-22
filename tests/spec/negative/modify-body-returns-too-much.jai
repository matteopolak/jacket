// A procedure `#modify` calls returns a message its header has no result for.
never :: (T: Type) -> bool {
    return false, "no";
}

f :: (x: $T) #modify never(T) {
}

main :: () {
    f(1);
}

// test.mode: "check-fail"
// test.diagnostic_contains: ":3:5: error[too-many-return-values]: too many return values"
