G :: #import "Greet"(LOUD = true);
using,only(plain) P :: #import "Greet";

main :: () {
    G.hello("you");
    P.hello("you");
    plain();
}
