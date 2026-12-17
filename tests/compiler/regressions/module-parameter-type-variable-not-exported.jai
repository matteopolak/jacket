// The type variable of a module parameter (`$I` in Basic's `REPLACEMENT_INTERFACE: $I/interface ...`)
// is a name inside the module only. A program that imports the module can declare a name equal to it.
#import "Basic";

I :: 5;
T :: "text";

main :: () {
    assert(I == 5);
    assert(T == "text");
}
// Cites: [@jblow-stream-2023-11-01-nightpiler, 1:25:19], [@jblow-stream-2019-01-29-libraries-discussion, 1:48:45]
