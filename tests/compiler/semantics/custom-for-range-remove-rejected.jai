// A numeric loop has no removable array, including when its body is inserted by a macro.
Sequence :: struct {}

for_expansion :: (sequence: Sequence, body: Code, flags: For_Flags) #expand {
    for `it: 0..3 {
        #insert body;
    }
}

main :: () {
    sequence: Sequence;
    for sequence remove;
}
// Cites: [@jblow-stream-2023-02-18-compiler-q-people, 1:41:21], [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 4:12:02]
