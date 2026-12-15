// A declaration inside a static `#if` keeps its place among the declarations around it: of two
// identical overloads, the one written second is the one reported.
#if true {
    f :: (a: int) {}
}

f :: (b: int) {}

main :: () {
    f(1);
}
