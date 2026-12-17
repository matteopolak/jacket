// test: only(.WINDOWS) timeout(30)
// `wide_to_utf8_new` gives the string for a UTF-16 buffer, whole or cut to a length, and an empty
// string for null.
#import "Basic";
U :: #import "Windows_Utf8";

main :: () {
    wide := U.utf8_to_wide_new("a\xc3\xa9\xe2\x82\xac");

    assert(wide != null);

    whole := U.wide_to_utf8_new(wide);
    prefix := U.wide_to_utf8_new(wide, 2);
    none := U.wide_to_utf8_new(null);

    assert(whole == "a\xc3\xa9\xe2\x82\xac");
    assert(prefix == "a\xc3\xa9");
    assert(none.count == 0);

    print("ok\n");
}

// Cites: [@luisthiamnye/butterytaskbar2, main.jai:242], [@colinbellino/jai-code-hot-reloading-example, library.jai:8]
//= stdout
//| ok
//= stderr
