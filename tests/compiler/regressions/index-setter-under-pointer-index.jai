// `m[3][0] = 5` where the row has `operator []=` and the matrix has both `operator []` and
// `operator *[]`: the setter's receiver `m[3]` is a place, so it comes from `operator *[]`,
// not from a copy `operator []` returns.
#import "Basic";

Row :: struct {
    cells: [4] s64;
}

operator [] :: (r: Row, i: s64) -> s64 {
    return r.cells[i];
}

operator []= :: (r: *Row, i: s64, value: s64) {
    r.cells[i] = value;
}

Matrix :: struct {
    rows: [4] Row;
}

operator [] :: (m: Matrix, i: s64) -> Row {
    return m.rows[i];
}

operator *[] :: (m: *Matrix, i: s64) -> *Row {
    return *m.rows[i];
}

main :: () {
    m: Matrix;

    m[3][0] = 5;
    assert(m.rows[3].cells[0] == 5);

    m[3][0] += 2;
    assert(m.rows[3].cells[0] == 7);

    p := *m;
    p.*[1][2] = 9;
    assert(m.rows[1].cells[2] == 9);

    // Reads still go through `operator []`.
    assert(m[3][0] == 7);
    print("ok\n");
}
