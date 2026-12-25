// Ours: each of these once ran and gave another result than the program says.
#import "Basic";

pick :: (x: float) -> string {
    return "float";
}

pick :: (x: int) -> string {
    return "int";
}

picked :: #procedure_of_call pick(1);

total :: (xs: ..int) -> int {
    t := xs.count * 100;
    for xs t += it;
    return t;
}

total34 :: #bake_arguments total(xs = .[3, 4]);

main :: () {
    assert(picked(2) == pick(2), "#procedure_of_call took %", picked(2));

    assert(total34() == 207, "a baked variadic summed to %", total34());

    print("ok\n");
}
