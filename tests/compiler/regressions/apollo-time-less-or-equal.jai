// `<=` compares two `Apollo_Time` values, signed and across the two halves, as `<` and `>=` do.
#import "Basic";

main :: () {
    small := Apollo_Time.{ 5, 0 };
    large := Apollo_Time.{ 2, 1 };
    negative := Apollo_Time.{ 0xffffffffffffffff, -1 };

    print("% % % % %\n", small <= large, large <= small, small <= small, negative <= small, small <= negative);
    assert(small <= large);
    assert(!(large <= small));
    assert(small <= small);
    assert(negative <= small);
    assert(!(small <= negative));
}
