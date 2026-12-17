// Ours: an expression inserted as a call argument is checked once, so an overloaded callee picks the overload by the
// type of the inserted expression.
#import "Basic";

Shield :: struct {
    value: int;
}

Weapon :: struct {
    value: int;
}

Soldier :: struct {
    shield: Shield;
    weapon: Weapon;
}

Reflect :: (target: *Shield, tag: int) -> int {
    return 1 + tag;
}

Reflect :: (target: *Weapon, tag: int) -> int {
    return 2 + tag;
}

Field :: (field: Code, tag: int) -> int #expand {
    return Reflect(#insert field, tag);
}

main :: () {
    soldier: Soldier;

    assert(Field(*soldier.shield, 10) == 11);
    assert(Field(*soldier.weapon, 10) == 12);
    print("ok\n");
}
