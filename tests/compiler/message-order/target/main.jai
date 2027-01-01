// The program of the "main" workspace. `build.jai` adds `LATE` and `added` during the build.
#import "Basic";

#load "parts.jai";

#placeholder LATE;

registry :: () -> int {
    total := 0;

    for commands() total += it;

    return total + LATE;
}

main :: () {
    item: Item;
    item.count = twice(3);
    print("% %\n", item, registry());
    print("%\n", twice(1.5));
}

// Called before it is declared.
commands :: () -> [] int {
    return int.[start(), stop()];
}

start :: () -> int {
    return 1;
} @command
stop :: () -> int {
    return 2;
} @command
