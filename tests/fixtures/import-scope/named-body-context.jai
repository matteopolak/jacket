// `Io :: #import` inside a body: the module's `#add_context` is in the Context before the test
// runner, lowered first, copies it. Without that, `context.io_scheduler` is stack garbage.
#import "Basic";
Testing :: #import "Extensions/Testing";

example :: (t: *Testing.Test) {
    Io :: #import "Extensions/Io";

    Io.io_run(() {
        print("ok\n");
    });
}

main :: () {
    Testing.run_example(example);
}
