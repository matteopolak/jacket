// Cites: [@gabrielmfern/forbear, forbear.jai:6913]
// The type of a `#code { ... }` block is `void`, so a macro that returns `body.type` takes a block as it takes an
// expression.
#import "Basic";

total := 0;

scope :: ($body: Code) -> body.type #expand {
    total += 1;

    #if body.type == void {
        #insert body;
    } else {
        return #insert body;
    }
}

main :: () {
    scope(#code {
        total += 10;
        total += 100;
    });
    assert(total == 111);

    value := scope(#code 5 + 6);

    assert(value == 11);
    assert(total == 112);
    print("ok\n");
}
