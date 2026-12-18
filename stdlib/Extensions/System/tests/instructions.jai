#import "Basic";
#import "Extensions/System";
#import "Extensions/Testing";

// Where the machine gives a counter, more work counts more instructions and a paused counter does
// not move; where it gives none, opening fails and says why.
counts_only_while_running :: (t: *Test) {
    counter: Instruction_Counter;
    if !open_instruction_counter(*counter) {
        expect(counter.error.count > 0);
        expect(counter.fd == -1);
        expect(instructions_counted(*counter) == 0);
        close(*counter);
        skip(t, counter.error);
    }

    defer close(*counter);

    expect(instructions_counted(*counter) == 0, "a new counter is paused");

    sum := 0;

    resume_counting(*counter);
    for 1..10_000 sum += it * it;

    pause_counting(*counter);
    first := instructions_counted(*counter);

    for 1..10_000 sum += it; // paused: not counted

    expect(instructions_counted(*counter) == first, "a paused counter keeps its count");

    resume_counting(*counter);
    for 1..100_000 sum += it * it;

    pause_counting(*counter);
    second := instructions_counted(*counter) - first;

    expect(first >= 10_000, tprint("% instructions for 10,000 iterations", first));
    expect(second > first * 5, tprint("ten times the work counted % against %", second, first));
    expect(sum != 0);
} @test

closing_twice_is_safe :: (t: *Test) {
    counter: Instruction_Counter;

    open_instruction_counter(*counter);
    close(*counter);
    close(*counter);
    expect(counter.fd == -1);
} @test
