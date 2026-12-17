// `m[3][0] = 5` writes through `operator *[]` for the inner index too: the target is a place,
// not a copy that `operator []` returns.
#import "Basic";

Row :: struct {
    cells: [4] s64;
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

Grid :: struct {
    cells: [4][4] s64;
}

operator [] :: (g: Grid, i: s64) -> [4] s64 {
    return g.cells[i];
}

operator *[] :: (g: *Grid, i: s64) -> *[4] s64 {
    return *g.cells[i];
}

main :: () {
    g: Grid;

    g[3][0] = 5;
    print("%\n", g.cells[3][0]);
    assert(g.cells[3][0] == 5);

    m: Matrix;

    m[3].cells[0] = 5;
    print("%\n", m.rows[3].cells[0]);
    assert(m.rows[3].cells[0] == 5);

    m[2].cells[1] += 7;
    print("%\n", m.rows[2].cells[1]);
    assert(m.rows[2].cells[1] == 7);

    // The read still uses `operator []`.
    row := m[3];

    assert(row.cells[0] == 5);
}
// Cites: [@jblow-clips-2026-10-20-jonathan-blow-why-jai-avoids-fixed, 0:15:47]
