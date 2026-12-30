// Spec conformance: docs/spec/modules/imports.md
#import "Basic";

// Import directive: the module name is searched for in the modules folder, as `Name.jai` or
// `Name/module.jai`; an import gives a value that names the module, and `using` brings its
// names in directly.
Counter :: #import "Spec_Imports_Counter";
Single :: #import "Spec_Imports_Single";
using Second :: #import "Spec_Imports_Second";

// Import parameters: a parenthesised list sets the module's parameters.
Stepped :: #import "Spec_Imports_Counter"(STEP = 5);

// `,file` and `,dir` find a module relative to this file; `,string` compiles its text.
FromDir :: #import,dir "modules/Spec_Imports_Counter";
FromFile :: #import,file "modules/Spec_Imports_Single.jai";
Inline :: #import,string "inline_value :: 77; inline_twice :: (x: int) -> int { return x * 2; }";

// The module name and file path may also be written in parentheses.
Paren :: #import("Spec_Imports_Single");
#load("support/imports_loaded.jai");

// Two loaded files may import one module under the same name.
Shared_Text :: #import "String";

// Named and selective imports: `using,only` brings just the listed names of a named import.
using,only(trim) Str :: #import "String";

// Enums: every enum is its own namespace, so members of two enums can share a name.
First_Enum :: enum {
    A;
    B;
}

Second_Enum :: enum {
    A;
    B;
}

// Selective imports: only the listed names come in.
Filtered :: #import,string "kept :: 5; hidden_one :: 6;";

using,only(kept) Filtered;

// A bare import of `.` style: `using` of the named import brings every name in.
program_constant :: 9;

// #load brings a source file into this file's namespace, in either direction.
// (The parenthesised form above already loaded it.) Another file of the module may load the same
// file: it is loaded once.
#load "support/imports_loads_again.jai";

// Scope directives: they govern the code after them until another one replaces them.
exported_here :: 1;

#scope_file

only_in_this_file :: 2;

#scope_export

exported_again :: 3;

#scope_file

file_helper :: () -> int {
    return only_in_this_file * 10;
}

#scope_export

reads_helper :: () -> int {
    return file_helper();
}

main :: () {
    // Named imports reach members through the name; `using` also makes them unqualified.
    assert(Single.single_value == 11);
    assert(Second.second_value == 22 && second_value == 22);

    // A module's `#load` shares its namespace, and its file scope stays private.
    assert(Counter.exported_after_load() == 142);

    // The same module imported twice with identical parameters is one instance.
    assert(Counter.bump() == 1);
    assert(FromDir.bump() == 2);
    assert(Counter.count == 2);

    // A different parameter list makes a separate module.
    assert(Stepped.step_value() == 5 && Counter.step_value() == 1);
    assert(Stepped.bump() == 5 && Stepped.bump() == 10 && Counter.count == 2);

    // File and string imports.
    assert(FromFile.single_value == 11);
    assert(Inline.inline_value == 77 && Inline.inline_twice(4) == 8);

    // Selective import.
    assert(kept == 5 && Filtered.hidden_one == 6);
    assert(trim("  a ") == "a" && !#exists(ends_with));

    // The parenthesised forms behave like the plain ones.
    assert(Paren.single_value == 11);

    // An import inside a procedure body acts on the module scope, not only the body.
    {
        #import "Math";
        assert(abs(-2) == 2);
    }

    assert(abs(-3) == 3);

    // Enum members live in the enum's namespace.
    assert(First_Enum.B == xx 1 && Second_Enum.A == xx 0);

    // Loads share the namespace both ways.
    assert(loaded_answer() == 10);
    assert(loaded_answer_again() == 10);

    // Scope directives.
    assert(exported_here == 1 && exported_again == 3 && reads_helper() == 20);

    // Two names that differ by module stay apart when reached through their module names.
    assert(Single.shared_name() == 1 && Second.shared_name() == 2);
}
