#import "Basic";

// A `[..] T` made from a `[] T` borrows the elements and owns nothing: releasing or resetting it
// frees nothing of the source, and the source stays usable.
main :: () {
    source: [] int;

    array_resize(*source, 4);

    borrowed: [..] int = source;

    array_free(borrowed);

    again: [..] int = source;

    array_reset(*again);
    assert(source.count == 4);

    grown: [..] int = source;

    array_add(*grown, 5);
    array_free(grown);
    assert(source.count == 4);
    array_free(source);
}
