// Return lists that are not items of the list around them.
main :: () {
    // The commas belong to the return list, so this list has two items.
    run(
        (x: int) -> bool, string {
            return true, "";
        },
        1,
    );

    // A return list in parentheses is a list of its own.
    run((x: int) -> (
        bool,
        string,
    ) {
        return true, "";
    });

    // Parameters of a parameter's procedure type are a list of their own.
    run(
        #type (cb: (
            a: int,
            b: int,
        ) -> int, n: int) -> void,
    );
}

// Outside a list every comma after a return value continues the return list, also inside the
// parentheses of a return list: `n: int` is a second return of `cb`.
get :: () -> (cb: (int) -> bool,
    n: int) {}

// A trailing directive ends the return list.
imports :: (
    a: (int) -> int #foreign lib "a",
    b: int,
) {}
