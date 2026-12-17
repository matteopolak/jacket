// Ours: a `#code` argument picks the overload with a `Code` parameter whichever overload is declared first, also when
// another overload takes a procedure at that position.
#import "Basic";

Result :: struct {
    value: int;
}

Submit :: (id: int, callback: (Result, bool) -> ()) -> int {
    callback(.{ value = id }, false);
    return id + 100;
}

Submit :: (id: int, code: Code) -> int #expand {
    result := id;
    #insert code;
    return result;
}

main :: () {
    seen := 0;
    handle := Submit(7, (result: Result, failed: bool) {
        assert(!failed);
    });

    assert(handle == 107);

    handle = Submit(7, #code {
        seen += 1;
    });
    assert(handle == 7 && seen == 1);
    print("ok\n");
}
