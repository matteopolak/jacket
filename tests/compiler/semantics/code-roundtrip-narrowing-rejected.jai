#import "Compiler";

rebuild :: (code: Code) -> Code {
    return compiler_get_code(compiler_get_nodes(code), code);
}

PI :: #insert #run rebuild(#code 3.14159265358979);

main :: () {
    narrowed: float32 = PI;
}
// Cites: [@jblow-stream-2026-01-27-compilersgiving, 2:15:01], [@understanding-types-time-2026-11-20-learning-jai-programming-episode-4, 0:29:49]
