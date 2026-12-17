#import "Basic";
P :: #import "Print_Color"()(USE_ANSI_CODES_ON_WINDOWS = true);

early_return :: () {
    P.with_console_color(.GREEN, #code {
        write_string("scope");
        return,invoker;
    }, style = .UNDERLINE);
    assert(false, "Code return must leave the enclosing procedure");
}

main :: () {
    P.print_color("color %", 42, color = .RED, style = .BOLD);
    early_return();
    P.print_color("error", color = .BG_BLUE, to_standard_error = true);
    print("ok\n");
}

// Cites: [@arnaudvalensi/squirrel-whisperer, src/tests.jai:21], [@4iwen/voxerra, engine/core/logging.jai:170]
//= stdout
//| \x1b[1;31mcolor 42\x1b[0m\x1b[4;32mscope\x1b[0mok
//= stderr
//| \x1b[0;44merror\x1b[0m
//\ no newline
