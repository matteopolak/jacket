#import "Basic";

// A macro declared inside a procedure reads that procedure's locals through a Scope,
// including through indexing and member access on what it finds.
Report :: struct {
    error: string;
    count: int;
}

main :: () {
    grid: [3][3] int;
    for i: 0..2 for j : 0..2 grid[i][j] = i * 3 + j;

    report: Report;

    record :: (message: string, c1 := #scope_caller) #expand {
        c1.report.error = message;
        c1.report.count += 1;
    }

    cell :: (i: int, j: int, scope := #scope_caller) -> int #expand {
        return scope.grid[i][j];
    }

    record("first");
    record("second");
    print("% % %\n", report.error, report.count, cell(2, 1));
}
