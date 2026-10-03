// Which C porting checks run, and on whose code.
Porting_Check_Options :: struct {
    // Leaves out code that comes from imported modules, so only the main program is checked.
    skip_imports := false;

    // Reports a fixed array that is passed where a procedure takes a pointer.
    arrays_in_calls := true;

    // Reports a fixed array that is assigned to a pointer.
    arrays_in_assignments := true;

    // Reports two small integers added without a cast to a wider integer between them.
    small_integer_sums := true;
}
