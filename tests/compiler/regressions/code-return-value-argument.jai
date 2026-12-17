// `#code return value` as the last argument is the code of a `return` with a value, with or without the backtick.
#import "Basic";

or_return :: (ok: bool, handler: Code) #expand {
    if !ok {
        #insert handler;
    }
}

first :: (ok: bool) -> *u8 {
    or_return(ok, #code return null);
    return cast(*u8) 8;
}

second :: (ok: bool) -> *u8 {
    or_return(ok, #code `return null);
    return cast(*u8) 8;
}

main :: () {
    assert(first(false) == null && first(true) != null);
    assert(second(false) == null && second(true) != null);
    print("ok\n");
}
// Cites: [@acoto87/jai-modules, meta/module.jai:105], [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:47:42]
