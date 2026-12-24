// Which line of the edited text is which line of the built one.
#import "Basic";
#import "Extensions/Testing";

BUILT :: "one\ntwo\nthree\nfour\n";

lines_keep_their_place_when_nothing_changed :: (t: *Test) {
    for 0..3 expect_equal(map_line(BUILT, BUILT, it), it);
} @test

lines_follow_insertions_and_removals :: (t: *Test) {
    edited := "zero\none\ntwo\nadded\nthree\nfour\n";

    expect_equal(map_line(BUILT, edited, 0), 1);
    expect_equal(map_line(BUILT, edited, 2), 4);
    expect_equal(map_line(edited, BUILT, 4), 2);
    // A line the built text does not have goes to the next one it does.
    expect_equal(map_line(edited, BUILT, 3), 2);
    expect_equal(map_line(edited, BUILT, 0), 0);
} @test

a_removed_line_goes_to_the_one_after_it :: (t: *Test) {
    edited := "one\nthree\nfour\n";

    expect_equal(map_line(BUILT, edited, 1), 1);
    expect_equal(map_line(BUILT, edited, 3), 2);
} @test

two_far_apart_edits_are_both_followed :: (t: *Test) {
    edited := "new\none\ntwo\nthree\nalso new\nfour\n";

    expect_equal(map_line(BUILT, edited, 1), 2);
    expect_equal(map_line(edited, BUILT, 5), 3);
} @test
