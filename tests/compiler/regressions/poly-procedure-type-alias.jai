// A `#type` alias whose parameters name a type variable (`*$T`) is a declaration like any other.
#import "Basic";

Iter :: #type (value: *$T, body: Code, flags: int);
Visitor :: #type (item: $T, count: int) -> $R;

main :: () {
    print("ok\n");
}
// Cites: [@jblow-2018-02-05-super-stream-sunday-q-compiler-debugging, 3:17:36]
