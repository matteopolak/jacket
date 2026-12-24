// A `` `defer `` stands in the statements of the macro itself, not in a block inside it.
later :: () #expand {
    if true {
        `defer done();
    }
}

done :: () {}

main :: () {
    later();
}
