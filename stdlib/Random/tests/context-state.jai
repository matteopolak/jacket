// The shared generator is the `random_state` field that the module adds to the context, so a thread given its own
// seed through `starting_context.random_state` draws a different sequence from the main thread.
// Cites: [@ostef/vk-engine, Source/Core/module.jai:20], [@4iwen/raytracing, src/viewer.jai:171]
#import "Basic";
R :: #import "Random";

main :: () {
    R.random_seed(cast(u64) 7);
    first := R.random_get();

    other: R.Random_State;

    R.random_seed(*other, cast(u64) 7);
    assert(R.random_get(*other) == first);

    R.random_seed(cast(u64) 7);
    assert(R.random_get(*context.random_state) == first);

    copy := context.random_state;

    R.random_seed(*context.random_state, cast(u64) 99);
    assert(R.random_get(*context.random_state) != R.random_get(*copy));
    print("ok\n");
}
