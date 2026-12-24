// Ours: the debug information jaic writes for where a local starts to exist, and for the names
// a `for` and a macro declare. Keep line numbers stable
// (crates/jaic-cli/tests/debug_info/locals.rs sets breakpoints by line).
#import "Basic";

Pair :: struct { first: int; second: int; }

for_expansion :: (pair: *Pair, body: Code, flags: For_Flags) #expand {
    for 0..1 {
        `it := ifx it == 0 then pair.first else pair.second;
        `it_index := it;
        #insert body;
    }
}

scaled :: (value: int, factor: int) -> int #expand {
    wide := value * factor;
    print("%\n", wide);  // line 18
    return wide;
}

main :: () {
    early := 1;
    print("%\n", early);  // line 24
    late := 2;
    print("%\n", late);  // line 26
    pair := Pair.{7, 8};
    for pair {
        print("% %\n", it, it_index);  // line 29
    }
    print("%\n", scaled(late, 10));
}
