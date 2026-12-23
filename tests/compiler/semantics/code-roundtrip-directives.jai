// Statement-level directives, loop-variable spellings and statement notes survive
// `compiler_get_nodes` / `compiler_get_code`.
#import "Basic";
#import "Compiler";

rebuild :: (code: Code) -> Code {
    return compiler_get_code(compiler_get_nodes(code), code);
}

Hue :: enum {
    RED;
    GREEN;
    BLUE;
}

counter: int;

bump :: () -> int {
    counter += 1;
    return counter;
}

#insert #run rebuild(#code {
    #scope_file
    file_private :: 5;

    #scope_module
    module_visible :: 6;

    #scope_export
    exported :: 7;

    #placeholder from_elsewhere;

    caller_total :: (caller := #scope_caller) -> int #expand {
        return caller.total;
    }

    add_later :: (caller := #scope_caller) #expand {
        defer,scope(caller) caller.total += 100;
    }

    with_doubled :: (value: int, body: Code) #expand {
        names :: #scope_make(#scope_parent(body));
        doubled := value * 2;
        #scope_bind(names)(doubled);
        #insert,scope(names) body;
    }

    weighted_sum :: (values: [] int) #expand {
        for `x, `i: values `sum += x * 10 + i;
    }

    sign_of :: (x: int) -> int {
        give :: (x: int) #expand {
            if x < 0 return,invoker -1;
        }

        give(x);

        return 1;
    }
});

main :: () {
    #insert #run rebuild(#code {
        out: [..] string;
        c := Hue.GREEN;

        if c == {
            case .RED;
                array_add(*out, "red");
            case .GREEN;
                array_add(*out, "green");
                #through;
            case .BLUE;
                array_add(*out, "blue");
        }

        assert(out.count == 2 && out[0] == "green" && out[1] == "blue");

        #run bump();
        assert(counter == 0);

        values := int.[3, 4, 5];
        sum := 0;

        weighted_sum(values);

        assert(sum == 3 * 10 + 4 * 10 + 5 * 10 + 0 + 1 + 2);

        total := 0;
        for #v2 1..4 total += it;

        assert(total == 10);
        assert(caller_total() == 10);

        {
            add_later();
            assert(total == 10);
        }

        assert(total == 110);

        with_doubled(21, #code {
            assert(doubled == 42);
        });
        assert(sign_of(-5) == -1 && sign_of(5) == 1);

        assert(file_private + module_visible + exported == 18);
    });
}
// Cites: [@jblow-stream-2026-01-27-compilersgiving, 2:15:01], [@reddit-2021-03-29-soa-memory-layout-still-focus-jai-gsqmqbi]
