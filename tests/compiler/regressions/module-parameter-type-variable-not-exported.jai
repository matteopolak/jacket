// The type variable of a module parameter (`$I` in Basic's `REPLACEMENT_INTERFACE: $I/interface ...`)
// is a name inside the module only. A program that imports the module can declare a name equal to it.
#import "Basic";

I :: 5;
T :: "text";

main :: () {
    assert(I == 5);
    assert(T == "text");
}
