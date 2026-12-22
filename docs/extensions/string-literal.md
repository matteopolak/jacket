# String literal locations

`String_Literal.location_of_byte(literal, byte)` maps a byte of a string literal's value back to its place in the source, so a compile-time check of a query, pattern or format string can report the exact character rather than the whole literal. It's `@experimental`.

```jai fragment
#import "Basic";
#import "Compiler";
String_Literal :: #import "Extensions/String_Literal";

// Rejects a tab in the literal, pointing at it.
no_tabs :: (code: Code) #expand {
    #run check(code);
}

check :: (code: Code) {
    literal := cast(*Code_Literal) compiler_get_nodes(code);
    for 0..literal._string.count - 1 {
        if literal._string[it] != #char "\t" continue;
        location, _ := String_Literal.location_of_byte(literal, it);
        compiler_report("a tab is not allowed here", location);
    }
}

main :: () {
    no_tabs("one two\tthree");
}
```

Checking this program reports the error under the `\t`:

```text
a.jai:20:21: error[metaprogram-report]: a tab is not allowed here
        no_tabs("one two\tthree");
                        ^
```

The literal node carries its file, start line and column, and the module rereads the file, finds the literal, decodes it as the lexer does and records the source offset of each output byte, so a byte that came from an escape maps to its backslash. Quoted literals are handled with every escape and line continuation, here-strings with the `,cr` and `,\%` flags, and columns are bytes. In the editor the file comes through the language server's overlay, so unsaved text counts. `byte == value.count` gives the end of the value, and `ok` is false when the decoded text differs from the node's `_string`, for a string built at compile time or a file that changed, in which case the location is where the literal starts, which is always safe to report at. A second form takes a start `Source_Code_Location` and the value, for code that only reports once it has those rather than the node.
