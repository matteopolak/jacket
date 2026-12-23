// `..` passes an array to a variadic parameter only.
take :: (x: [] int) {}

main :: () {
    values := int.[1, 2];
    through := take;
    through(..values);
}
