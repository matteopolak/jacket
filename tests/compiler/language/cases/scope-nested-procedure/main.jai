#import "Basic";

later :: (caller := #scope_caller) #expand {
    inner :: () {
        print("%\n", caller.value);
    }

    inner();
}

main :: () {
    value := 3;
    later();
}
