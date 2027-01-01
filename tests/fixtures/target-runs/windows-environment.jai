#import "Basic";
#import "Compiler";

crt :: #system_library "msvcrt";
getenv :: (name: *u8) -> *u8 #foreign crt;

#run {
    root := compiler_get_nodes(#code 1);
    value := getenv("JACKET_BYTES");

    assert(value != null, "unset");
    // A value is bytes, whether or not they are UTF-8.
    assert(value[0] == #char "a" && value[1] == 0xff && value[2] == 0, "bytes %", value[1]);
}

main :: () {}
