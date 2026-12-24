// `%b` reads `true` or `false` up to whatever the format expects next.
// Ours: found by review of the module.
#import "Basic";
#import "String";
#import "Extensions/Testing";

stops_before_punctuation :: () {
    first, second: bool;

    expect(scan2("true,false", "%b,%b", *first, *second));
    expect(first && !second);

    number: int;

    expect(scan2("False}5", "%b}%d", *first, *number));
    expect(!first);
    expect_equal(number, 5);
    expect(scan2("[ TRUE]", "[%b]", *first));
    expect(first);
}

refuses_a_longer_word :: () {
    value: bool;

    expect(!scan2("trueish", "%b", *value));
    expect(!scan2("false_1", "%b", *value));
    expect(!scan2("tru", "%b", *value));
}
