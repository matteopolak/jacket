// `#line`, `#file` and `#filepath` keep their values in code a `#run` reads after it has done
// something a second attempt could not repeat.
#import "Basic";
#import "Compiler";
PP :: #import "Program_Print";

printed :: (code: Code) -> string {
    builder: String_Builder;
    assert(PP.print_expression(*builder, compiler_get_nodes(code)));

    return builder_to_string(*builder);
}

main :: () {
    text :: #run -> string {
        compiler_report("reading code", mode = .INFO);

        return printed(#code .[#line, 0]);
    };

    assert(text == ".[18, 0]", "%", text);

    paths :: #run -> string {
        compiler_report("reading code", mode = .INFO);

        return printed(#code .[#file, #filepath]);
    };

    assert(paths != "");
    print("location directives ok\n");
}
