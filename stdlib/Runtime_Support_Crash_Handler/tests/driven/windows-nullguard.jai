// Separate O0 safety regression: the Jai guard must run before native SEH.
main :: () {
    Win.SetErrorMode(Win.GetErrorMode() | 2);
    address := cast(*u8) 1;
    address.* = 23;
}

#scope_file
Win :: #import "Windows";
