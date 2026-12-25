// Ours: each of these once ran and gave another result than the program says.
#import "Basic";

pick :: (x: float) -> string {
    return "float";
}

pick :: (x: int) -> string {
    return "int";
}

picked :: #procedure_of_call pick(1);

main :: () {
    assert(picked(2) == pick(2), "#procedure_of_call took %", picked(2));

    print("ok\n");
}
