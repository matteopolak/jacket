// test: compile_fail("Csv: invalid escape in a quoted @csv option value")
#import "Basic";
#import "Extensions/Csv";

Row :: struct {
    name: string; @csv(name="a\q")
}

main :: () {
    rows, error := from_csv(Row, "a\nx\n", .{ header = true });

    print("% %\n", rows.count, error.kind);
}
