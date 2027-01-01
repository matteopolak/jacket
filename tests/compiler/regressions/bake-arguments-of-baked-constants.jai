// `#bake_arguments` of a procedure that `#bake_constants` made keeps the type it fixed, so a
// literal argument still takes it (ostef/Linalg's `QuatfFromEulerAnglesYXZ`).
//
// Ours: jaic's own regression
#import "Basic";

V :: struct(T: Type) {
    x: T;
}

Order :: enum {
    A;
    B;
}

f :: (e: V($T), $$order: Order) -> V(T) {
    #if order == .B return .{ e.x * 2 };
    else return e;
}

for_floats :: #bake_constants f(T = float32);
for_floats_b :: #bake_arguments for_floats(order = .B);

main :: () {
    v := for_floats_b(.{ x = 4 });

    assert(type_of(v) == V(float32));
    assert(v.x == 8);
}
