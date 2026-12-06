// A module cannot see the importing program's global names.
reads_program_global :: () -> int {
    return program_global;
}
