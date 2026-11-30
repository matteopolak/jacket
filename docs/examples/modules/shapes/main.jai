#import "Basic";
#import "Geometry";
#load "report.jai";

main :: () {
    shapes := Shape.[
        .{ kind = .CIRCLE, size = 1 },
        .{ kind = .SQUARE, size = 2 },
    ];
    report(shapes);
}
