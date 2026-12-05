#scope_module
hex_value :: (c: s32) -> s32 {
    if c >= #char "0" && c <= #char "9" return c - #char "0";
    if c >= #char "A" && c <= #char "F" return c - #char "A" + 10;
    if c >= #char "a" && c <= #char "f" return c - #char "a" + 10;
    return -1;
}

#scope_file

J :: #import "Jai_Lexer";
Basic :: #import "Basic";
