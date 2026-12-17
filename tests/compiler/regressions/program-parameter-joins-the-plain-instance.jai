// A program parameter set by an import goes to the instance a plain import of the module gets,
// whatever instances with other ordinary parameters were imported before it.
#import "Basic";

Wide :: #import "Mixed_Params"(WIDTH = 2);
Plain :: #import "Mixed_Params";
Traced :: #import "Mixed_Params"()(TRACE = true);

main :: () {
    assert(Plain.bump() == 1);
    assert(Traced.bump() == 2);
    assert(Wide.bump() == 1);
    assert(Wide.width() == 2 && Plain.width() == 1);
    assert(Plain.traced() && Traced.traced());
    print("ok\n");
}
// Cites: [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 0:47:51], [@jblow-stream-2021-07-02-making-thing, 1:00:26]
