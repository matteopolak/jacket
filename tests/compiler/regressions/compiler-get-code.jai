// compiler_get_code turns an edited node tree back into Code that resolves names where
// the original code was written.
#import "Basic";
#import "Compiler";

double_literals :: (code: Code) -> Code {
    root, expressions := compiler_get_nodes(code);
    for expressions {
        if it.kind != .LITERAL continue;
        literal := cast(*Code_Literal) it;
        if literal.value_type == .NUMBER literal._s64 *= 2;
    }

    return compiler_get_code(root);
}

apply :: (code: Code) #expand {
    changed :: #run double_literals(code);
    #insert changed;
}

total := 1;

program_result :: () -> s64 {
    step :: #code {
        total += 5;
    };

    apply(step);
    apply(step);

    if total != 21 {
        print("total = %\n", total);
        return 1;
    }

    return 0;
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";
// Cites: [@jblow-stream-2021-07-11-someday-we-will-have-created-enough, 1:17:14], [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:53:44]
