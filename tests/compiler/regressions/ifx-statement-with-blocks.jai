// An `ifx` written as a statement with block bodies that end in statements, not values, runs as an
// `if`: the blocks assign, and nothing uses a value.
#import "Basic";

main :: () {
    grid: [3][3] u8;

    for y: 0..2 for x : 0..2 {
        ifx y == 1 || x == 1 {
            grid[y][x] = 1;
        } else {
            grid[y][x] = 2;
        }
    }

    total := 0;
    for y: 0..2 for x : 0..2 total += grid[y][x];

    assert(total == 5 * 1 + 4 * 2);

    flag := false;

    ifx total > 0 {
        flag = true;
    }

    assert(flag);

    // A block that ends in an expression still gives the `ifx` its value.
    value := ifx flag {
        total += 1;
        total;
    } else {
        0;
    };

    assert(value == 14);
    print("ok\n");
}
// Cites: [@mimhufford/adventofcode, 2019/18.jai:14]
