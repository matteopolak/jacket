// `#code return` with no value, as an argument, is the code of a bare `return`.
#import "Basic";

or_return :: (ok: bool, handler: Code) #expand {
    if !ok {
        #insert handler;
    }
}

run :: (ok: bool) {
    or_return(ok, #code return);
    print("reached\n");
}

main :: () {
    run(true);
    run(false);
    print("ok\n");
}
// Cites: [@acoto87/jai-modules, meta/module.jai:105], [@jblow-stream-2021-07-28-harvey-dent-can-we-trust-him-xjpdfu7zjyy, 0:47:42]
