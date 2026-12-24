// A comment before code on the same line: the lines that continue the statement keep their offset.
main :: () {
    /* first */ x := 1 +
        2;
    /* second */ y := x
        + 3;
    /* third */
    z := y +
        4;
    if x == {
        /* arm */ case 1; print("%\n",
            x);
        case;
            /* sum */ z += y +
                1;
    }
}
