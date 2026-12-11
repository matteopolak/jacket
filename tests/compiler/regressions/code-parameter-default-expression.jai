// A macro's `Code` parameter whose default is an expression rather than `#code` takes that expression as its
// code when the call leaves it out, including inside an argument that is itself a `Code` parameter's value.
#import "Basic";

add :: (target: *s64, amount: Code = 5) #expand {
    target.* += #insert amount;
}

touch :: (target: *s64, body: Code = "") #expand {
    target.* += 1;
}

run :: ($body: Code) -> body.type #expand {
    #if body.type == void {
        #insert body;
    } else {
        return #insert body;
    }
}

main :: () {
    total: s64;

    add(*total);
    assert(total == 5);
    add(*total, 10);
    assert(total == 15);
    touch(*total);
    assert(total == 16);
    run(touch(*total));
    assert(total == 17);
}
