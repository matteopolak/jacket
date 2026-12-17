// A compiled regex gives everything it allocated back to `free`, and a pattern that does not compile
// leaves nothing behind.
#import "Basic";
Regex :: #import "Extensions/Regex";
#load "../../test-support/counting-allocator.jai";

PATTERNS :: string.["a+b", "(?<year>[0-9]{4})-(?<month>[0-9]{2})", "\\p{Greek}+|[^x]*y", "(?i)hello\\b", "(a|ab)(c|bcd)"];

main :: () {
    tally: Tally;
    scoped := context;

    scoped.allocator = .{ tally_proc, *tally };

    push_context scoped {
        for PATTERNS {
            re, error_ok := Regex.compile(it);
            ok := error_ok.kind == .NONE;

            assert(ok);
            assert(Regex.is_match(*re, "xaab 2026-10 hello ac y"));

            matches := Regex.find_all(*re, "2026-10 hello aab");

            array_free(matches);
            Regex.free(*re);
        }

        {
            re, error_ok := Regex.compile("(?<a>[a-z])([0-9])");
            ok := error_ok.kind == .NONE;

            assert(ok);
            replaced := Regex.replace_all(*re, "a1 b2 c3", "$2$a");

            assert(replaced == "1a 2b 3c");
            free(replaced.data);
            Regex.free(*re);
        }

        _, error_ok := Regex.compile("(unclosed");
        ok := error_ok.kind == .NONE;

        assert(!ok);
    }

    assert(tally.outstanding == 0);
    print("ok\n");
}

//= stdout
//| ok
