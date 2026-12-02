// An operator on operands of a user type also finds the overloads declared beside that type, so
// a generic procedure or macro in a module that does not import the type's module still applies
// them.
#import "Basic";
#import "Operand_Shapes";
#import "Operand_Generic";

main :: () {
    a := Vec2.{ 1, 2 };
    b := Vec2.{ 3, 6 };

    mid := lerp(a, b, 0.5);
    scaled := scaled_first(2, a);
    neg := negated(a);
    sum := total(Vec2.[a, b, a]);
    twice := doubled(b);
    joined := combine(a, b, #code left + right);

    print("lerp %, %\n", mid.x, mid.y);
    print("scaled %, %\n", scaled.x, scaled.y);
    print("negated %, %\n", neg.x, neg.y);
    print("total %, %\n", sum.x, sum.y);
    print("same % %, differ % %\n", same(a, a), same(a, b), differ(a, b), differ(b, b));
    print("second %\n", second(b));
    print("doubled %, %\n", twice.x, twice.y);
    print("combine %, %\n", joined.x, joined.y);

    p := Pair(int).{ 1, 2 };
    q := Pair(int).{ 10, 20 };
    pq := sum_of(p, q);
    pairs := total(Pair(int).[p, q, p]);

    print("pair %, %; same % %\n", pq.first, pq.second, same(p, p), same(p, q));
    print("pair total %, %\n", pairs.first, pairs.second);

    assert(mid == .{ 2, 4 });
    assert(scaled == .{ 2, 4 });
    assert(neg == .{ -1, -2 });
    assert(sum == .{ 5, 10 });
    assert(same(a, a) && !same(a, b) && differ(a, b) && !differ(b, b));
    assert(second(b) == 6);
    assert(twice == .{ 6, 12 });
    assert(joined == .{ 4, 8 });
    assert(pq.first == 11 && pq.second == 22);
    assert(same(p, p) && !same(p, q));
    assert(pairs.first == 12 && pairs.second == 24);

    print("ok\n");
}
