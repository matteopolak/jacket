// Sampled truncation sweeps: small inputs are cut everywhere, large ones at their edges and evenly between.
#import "Basic";
#import "Extensions/Testing";

tried :: (count: s64) -> s64 {
    total: s64;

    for length: 0..count - 1 if sampled_cut(length, count) total += 1;

    return total;
}

small_inputs_are_cut_at_every_length :: () {
    for 0..193 expect_equal(tried(it), it);
} @test

large_inputs_keep_their_edges_and_a_fixed_number_of_cuts :: () {
    expect(tried(10000) < 200);
    expect(tried(1000000) < 200);

    for length: 0..31 expect(sampled_cut(length, 10000));
    for length: 9968..9999 expect(sampled_cut(length, 10000));

    expect(!sampled_cut(5001, 10000));
    expect(sampled_cut(5047, 10000)); // a multiple of 10000 / 97
} @test
