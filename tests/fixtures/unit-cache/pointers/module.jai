// A constant array of strings holds pointers to the bytes of the strings: the records write
// each as the string it points at.
#scope_export

NAMES :: string.["one", "two"];

size :: () -> s64 {
    return NAMES.count;
}
