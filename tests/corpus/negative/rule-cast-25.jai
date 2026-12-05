// A string literal converts to *u8, but a `string` variable does not.
main :: () {
    s := "text";
    p: *u8 = s;
}
