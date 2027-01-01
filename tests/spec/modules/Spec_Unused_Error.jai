// A module with a type error in a procedure: it is reported only to a program that uses the procedure.
sound :: () -> int {
    return 7;
}

unsound :: () -> int {
    return "not a number";
}
