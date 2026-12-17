// Cites: [@ivo-balbaert/the_way_to_jai, examples/13/13.4_enum_methods.jai:23], [@kevinw/jai-shooter, src/obj_loader.jai:35]
// `Enum.loose` is the type that takes any value of the enum's integer type, in a declaration, a parameter and a cast.
#import "Basic";

Direction :: enum {
    EAST;
    NORTH;
    WEST;
    SOUTH;
}

next_raw :: (value: Direction.loose) -> int {
    return cast(int) value + 1;
}

main :: () {
    y: Direction.loose;
    y = 3;
    assert(cast(int) y == 3);

    z := cast(Direction.loose) Direction.WEST;

    assert(cast(int) z == 2);
    assert(next_raw(Direction.NORTH) == 2);
    assert(next_raw(7) == 8);
    print("ok\n");
}
