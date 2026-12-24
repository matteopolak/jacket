// Ours: reference values from independent implementations of the published definitions, written by the generator at test time.
// Reference values for every curve, cubic-bezier, steps, damp and the spring, from an independent
// implementation (Penner's equations as published, CSS Easing Level 1 algorithms, closed forms).
#import "Basic";
#import "Math";
#import "Extensions/Testing";
#import "Extensions/Ease";

Curve_Case :: struct {
    name: string;
    curve: Easing;
    values: [21] float64; // at t = 0, 0.05, ... 1
}

Bezier_Case :: struct {
    x1: float32;
    y1: float32;
    x2: float32;
    y2: float32;
    t: float32;
    want: float64;
}

Steps_Case :: struct {
    n: int;
    jump: Step_Jump;
    t: float32;
    want: float64;
}

Damp_Case :: struct {
    start: float32;
    target: float32;
    rate: float32;
    dt: float32;
    want: float64;
}

Spring_Case :: struct {
    frequency: float32;
    start: float32;
    velocity: float32;
    target: float32;
    dt: float32;
    value: float64;
    speed: float64;
}

generated_within :: (got: float64, want: float64, tolerance: float64, label: string, loc := #caller_location) {
    if abs(got - want) <= tolerance return;
    expect(false, tprint("%: got %, want % (tolerance %)", label, got, want, tolerance), loc = loc);
}

Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

// The tables, written by tools/conformance/ease/generate.py into the output directory when the tests run.
#insert #run,host Env_Output_File.read_entire_file(Env_Output.output_path("ease-conformance/cases.jai"));

curves_match_reference_values :: () {
    for GENERATED_CURVES {
        for k: 0..20 {
            t := cast(float32) k / 20;
            generated_within(it.curve(t), it.values[k], 0.00002, tprint("% at %", it.name, t));
        }
    }
} @test

cubic_bezier_matches_reference_values :: () {
    for GENERATED_BEZIERS {
        label := tprint("cubic-bezier(%, %, %, %) at %", it.x1, it.y1, it.x2, it.y2, it.t);
        generated_within(cubic_bezier(it.x1, it.y1, it.x2, it.y2, it.t), it.want, 0.00002, label);
    }
} @test

steps_match_reference_values :: () {
    for GENERATED_STEPS {
        label := tprint("steps(%, %) at %", it.n, it.jump, it.t);
        generated_within(steps(it.n, it.t, it.jump), it.want, 0.0000005, label);
    }
} @test

damp_matches_the_closed_form :: () {
    for GENERATED_DAMPS {
        label := tprint("damp from % to % rate % dt %", it.start, it.target, it.rate, it.dt);
        generated_within(damp(it.start, it.target, it.rate, it.dt), it.want, 0.0001, label);
    }
} @test

spring_matches_the_closed_form :: () {
    for GENERATED_SPRINGS {
        label := tprint("spring w % from % v % to % after %", it.frequency, it.start, it.velocity, it.target, it.dt);

        // One step of the whole interval, and ten steps of a tenth of it, give the exact solution.
        whole := make_spring(it.start, it.frequency);
        whole.velocity = it.velocity;
        value := update(*whole, it.target, it.dt);

        generated_within(value, it.value, 0.0002, label);
        generated_within(whole.velocity, it.speed, 0.002, label);

        split := make_spring(it.start, it.frequency);
        split.velocity = it.velocity;
        for step: 1..10 value = update(*split, it.target, it.dt / 10);

        generated_within(value, it.value, 0.0005, label);
        generated_within(split.velocity, it.speed, 0.005, label);
    }
} @test
