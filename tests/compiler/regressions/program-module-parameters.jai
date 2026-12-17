// Program parameters (the second #module_parameters list) configure the one shared
// instance: a plain import and a configuring import see the same types and values.
// jailint: allow-file(unused_variable) -- the declarations only type-check the API.
#import "Basic";
#import "Program_Param";
Configured :: #import "Program_Param"()(VERBOSE = true);

main :: () {
    m: Message;
    n: Configured.Message = m;
    assert(is_verbose() && Configured.is_verbose());
}
// Cites: [@jblow-stream-2021-07-02-making-thing, 0:28:04], [@jblow-stream-2021-07-02-making-thing, 0:29:16]
