// A polymorphic struct cannot take context arguments (after `,,`) when baked.
Pair :: struct($T: Type) {
    a: T;
}

IntPair :: #bake_arguments Pair(T = int,, allocator = context.allocator);

main :: () {
    p: IntPair;
}
// Cites: [@jblow-stream-2021-03-22-compiler-fixins, 5:01:29], [@kevin-finn-2021-08-02-experimenting-before-after-hooks-writing-specs, 0:44:20]
