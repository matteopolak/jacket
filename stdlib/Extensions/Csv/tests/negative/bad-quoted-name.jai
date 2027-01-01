// test: compile_fail("unknown string escape")
#import "Basic";
#import "Extensions/Csv";

Row :: struct {
    name: string; @Csv(name="a\q")
}

main :: () {
    rows, error := from_csv(Row, "a\nx\n", .{ header = true });

    print("% %\n", rows.count, error.kind);
}
