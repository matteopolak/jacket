// `using Module.global;` at file scope brings the members of another module's global variable
// into scope (Simp does this with `GL.gl_procs`); the global was read as a constant before.
#import "Basic";
Table :: #import "Using_Global";

using Table.procs;

main :: () {
    Table.load_procs();
    assert(answer() == 42);
}
// Cites: [@jblow-stream-2019-10-01-dank-compiler-improvement-memes, 1:53:02], [@accu-conference-2019-04-18-jai-programming-language-what-can-we, 0:06:46]
