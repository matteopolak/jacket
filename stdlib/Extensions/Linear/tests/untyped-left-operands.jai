// An untyped literal on the left of an operator reaches the matrix operators' `#modify` blocks as
// `void`, whose type info has no member list: they must read it as a type with no members, not
// read past it.
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Linear";

untyped_literal_beside_a_vector :: () {
    v := Vec3.{ 1, 2, 3 };

    expect(.{ 1, 2, 3 } * v == Vec3.{ 1, 4, 9 }, "literal * vector");
    expect(.{ 1, 2, 3 } + v == Vec3.{ 2, 4, 6 }, "literal + vector");
    expect(.{ 4, 6, 8 } - v == Vec3.{ 3, 4, 5 }, "literal - vector");
    expect(.{ 1, 2, 3 } * Vec3.{ 2, 2, 2 } == Vec3.{ 2, 4, 6 }, "literal * typed literal");
} @test

untyped_literal_beside_a_matrix :: () {
    m := Mat3.IDENTITY;

    expect(m * .{ 1, 2, 3 } == Vec3.{ 1, 2, 3 }, "matrix * literal");
} @test
