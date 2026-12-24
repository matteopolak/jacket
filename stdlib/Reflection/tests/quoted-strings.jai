// Ours: a quoted string keeps its backslashes, except where one is needed to hold a quote.
#import "Basic";
#import "Reflection";

check :: (text: string, expected: string, rest := "") {
    value: string;
    cursor := text;

    assert(set_value_from_string(value, *cursor), "% did not read", text);
    assert(value == expected && cursor == rest, "% read as % with % left", text, value, cursor);
    free(value);
}

main :: () {
    check("\"say \\\"hi\\\"\" rest", "say \"hi\"", " rest");
    check("\"end\\\\\"", "end\\");
    check("\"a\\\\\\\"b\"", "a\\\"b");

    // Text that read before reads the same.
    check("\"C:\\temp\\new\"", "C:\\temp\\new");
    check("\"a\\\\b\"", "a\\\\b");
    check("\"C:\\dir\\\"", "C:\\dir\\");

    value := "kept";

    assert(!set_value_from_string(value, "\"open") && value == "kept");
    print("ok\n");
}

//= stdout
//| ok
