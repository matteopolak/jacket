#import "Compiler";

rebuild :: (code: Code) -> Code {
    return compiler_get_code(compiler_get_nodes(code), code);
}

HUGE :: #insert #run rebuild(#code 1.0e39);

main :: () {
    narrowed: float32 = HUGE;
}
