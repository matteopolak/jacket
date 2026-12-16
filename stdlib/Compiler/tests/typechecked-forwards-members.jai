#import "Basic";
#import "Compiler";

// A type checked item reads like the node it holds: `declaration.name` and `declaration.enclosing_load` work
// without going through `expression`.
main :: () {
    file: Message_File;
    node: Code_Declaration;

    node.name = "answer";
    node.enclosing_load = *file;

    checked: Typechecked(Code_Declaration);

    checked.expression = *node;
    assert(checked.name == "answer");
    assert(checked.enclosing_load == *file);
    assert(checked.expression.name == "answer");
    print("ok\n");
}

//= stdout
//| ok
//= stderr
