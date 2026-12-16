// Module for tests/compiler/regressions/program-parameter-joins-the-plain-instance.jai: one
// ordinary parameter, one program parameter and a counter each instance owns.
#module_parameters (WIDTH := 1)(TRACE := false);

hits: int;

bump :: () -> int {
    hits += 1;
    return hits;
}

width :: () -> int {
    return WIDTH;
}

traced :: () -> bool {
    return TRACE;
}
