// A macro's `Code` parameter that has a `#code` default runs that code when the call leaves it out.
#import "Basic";

counter: s64;

run_twice :: (body := #code {
    counter += 100;
}) #expand {
    #insert body;
    #insert body;
}

main :: () {
    run_twice();
    assert(counter == 200);
    run_twice(#code {
        counter += 1;
    });
    assert(counter == 202);
}
