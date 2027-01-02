// Ours: a struct parameter the procedure only reads, which is the caller's value, not a copy.
#import "Basic";

Door :: struct {
    id: int;
    width: int;
}

total :: (door: Door) -> int { return door.id + door.width; }

main :: () {}

#run {
    print("%\n", total(.{7, 2}));
};
