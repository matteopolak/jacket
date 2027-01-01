// Ours: part of the program `build.jai` builds and reads the notes of.
// A command takes nothing or strings; `build.jai` refuses this one.
#import "Basic";

fine :: () {} @command

count_to :: (limit: int) {
    for 1..limit print("%\n", it);
} @command

main :: () {}
