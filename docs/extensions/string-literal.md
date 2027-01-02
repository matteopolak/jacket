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

A byte that came from an escape maps to its backslash. Quoted literals are handled with every escape and line continuation, and here-strings with the `,cr` and `,\%` flags. Columns count bytes, `byte == value.count` gives the end of the value, and in the editor unsaved text counts.

`ok` is false when the source no longer decodes to the node's `_string`, as with a string built at compile time or a file that has changed. The location is then where the literal starts, which is always safe to report at. A second form takes the literal's start `Source_Code_Location` and its value, for code that has those and not the node.
