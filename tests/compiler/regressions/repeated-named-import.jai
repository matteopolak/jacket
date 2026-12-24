// Two loaded files may each import a module under one name, when both name the same instance.
#load "repeated-named-import/first.jai";
#load "repeated-named-import/second.jai";

main :: () {
    first();
    second();
}

// test.stdout: "4\n6\n"
// Ours: a named import repeated in another file is one name
