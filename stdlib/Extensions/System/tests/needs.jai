// Ours: what a run declares about its machine, as `jacket test --needs` names it.
#import "Basic";
#import "Extensions/System";
#import "Extensions/Testing";

a_list_of_needs_names_each_capability :: (t: *Test) {
    expect(needs_listed("gpu", "gpu"));
    expect(needs_listed("display,gpu,audio_device", "gpu"));
    expect(needs_listed("display, gpu ,audio_device", "audio_device"));
    expect(!needs_listed("", "gpu"));
    expect(!needs_listed("display,audio_device", "gpu"));
    expect(!needs_listed("gpus,xgpu", "gpu"));
    expect(!needs_listed("gpu", ""));
} @test

the_run_declares_nothing_unless_it_says_so :: (t: *Test) {
    expect(needs_declared("a_capability_nobody_declares") == needs_listed(environment_variable("JACKET_NEEDS"), "a_capability_nobody_declares"));
} @test
