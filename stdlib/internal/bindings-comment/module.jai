// A position in a header file: the file handle libclang gave, then the line and column.
Position :: struct {
    file: *void;
    line: u32;
    column: u32;
}

// The documentation comment of a declaration.
//
// `location` is set when the comment stands on lines of its own before the declaration.
Note :: struct {
    text: string;
    location: Position;
}
