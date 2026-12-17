// An `#import` written inside a procedure body joins the module's imports, like a top-level
// anonymous one: another file of the same module can use its names.
#import "Basic";
Scope :: #import "Body_Import_Scope";

main :: () {
    assert(Scope.root_of_sixteen() == 4);
    assert(Scope.root_of_nine() == 3);
    print("ok\n");
}
// Cites: [@karl-zylinski-2025-08-12-morning-stream-some-more-jai, 0:41:49], [@jblow-stream-2023-06-28-programming-language-user-q, 1:09:51]
