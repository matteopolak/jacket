// A constant array of strings holds pointers into the compiler's memory: it cannot be written
// to an artifact, so the unit is marked `unserializable`.
#scope_export

NAMES :: string.["one", "two"];

size :: () -> s64 {
    return NAMES.count;
}
