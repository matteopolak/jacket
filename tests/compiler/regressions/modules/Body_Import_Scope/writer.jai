// The only file that writes the import, inside a procedure body.
root_of_sixteen :: () -> float {
    #import "Math";
    return sqrt(cast(float) 16.0);
}
