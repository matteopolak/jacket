// rules: opov.12
// `g[i] = .{...}` builds the literal as the `operator []=` value parameter.
#import "Basic";

Point :: struct {
    x, y: int;
}

Grid :: struct {
    cells: [4] Point;
}

operator [] :: (grid: Grid, index: int) -> Point {
    return grid.cells[index];
}

operator []= :: (grid: *Grid, index: int, value: Point) {
    grid.cells[index] = value;
}

main :: () {
    grid: Grid;

    for 0..3 {
        grid[it] = .{ it, it * 2 };
    }

    point := grid[3];

    assert(point.x == 3 && point.y == 6);

    grid[1] = .{ 5, 6 };
    assert(grid.cells[1].y == 6);
}
