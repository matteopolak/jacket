#import "Basic";

Color :: enum { RED; GREEN; BLUE; }

Flags :: enum_flags { READ; WRITE; EXEC; }

Point :: struct {
    x: s64;
    y: s64;
}

Shape :: struct {
    name: string;
    origin: Point;
    color: Color;
    perms: Flags;
    ratio: float64;
}

inspect :: (count: s64) -> s64 {
    numbers: [4] s64 = .[10, 20, 30, 40];
    label := "hello";
    origin := Point.{3, 4};
    shape := Shape.{"box", .{1, 2}, .GREEN, .READ | .EXEC, 2.5};
    view: [] s64 = numbers;
    pointer := *origin;
    flag := true;
    total := 0;
    for i: 0..count-1 {
        total += numbers[i];
        if i == 2 flag = false;
    }
    return total;
}

TOTAL :: #run,host inspect(3);

main :: () {
    print("%\n", TOTAL);
}
