#import "Basic";
#import "Hash_Table";

Entity :: struct { id: int; name: string; }
Door :: struct { using entity: Entity; open: bool; }
Handle :: struct { using target: *Door; }
Slot :: union kind: Type { s64 ,, number: s64; string ,, text: string; }

#run {
    door: Door;
    door.id = 7;
    door.name = "front";
    handle := Handle.{*door};
    slot: Slot;
    slot.kind = string;
    slot.text = "hi";
    any: Any = slot;
    ages: Table(string, int);
    table_add(*ages, "ada", 36);
    table_add(*ages, "bo", 5);
    print("%\n", ages.count);
}

main :: () {}
