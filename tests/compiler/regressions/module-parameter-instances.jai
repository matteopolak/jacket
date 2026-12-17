// A module imported with different parameters is a separate instance: a plain import after a
// configured one does not join it.
#import "Basic";

Loud :: #import "Instance_Flag"(LOUD = true);
Quiet :: #import "Instance_Flag";

main :: () {
    assert(Loud.is_loud());
    assert(!Quiet.is_loud());
    print("ok\n");
}
// Cites: [@jblow-stream-2021-07-02-making-thing, 0:26:08], [@jblow-stream-2021-07-02-making-thing, 2:47:21]
