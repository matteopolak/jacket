// Ours: what a run declares about its machine, which `jacket test` gives its programs in `JACKET_NEEDS`.
#import "Basic";
#import "String";
#import "Extensions/System";
#import "Extensions/Testing";

// The run's own list says which capabilities are declared: the same names, split on commas, and no others.
the_declared_names_are_the_ones_in_the_environment :: (t: *Test) {
    listed := split(environment_variable("JACKET_NEEDS"), #char ",");

    defer free(listed.data);

    for listed {
        name := trim(it);
        if name.count expect(needs_declared(name), name);
    }

    expect(!needs_declared("a_capability_nobody_declares"));
    expect(!needs_declared(""));
    expect(!needs_declared("gpu,display"));
} @test
