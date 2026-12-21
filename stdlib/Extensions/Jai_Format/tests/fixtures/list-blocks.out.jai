// A list holding a block is not joined; with a trailing comma it is one item per line. A list with a
// procedure type's `->` is left as written.
main :: () {
    run(a,
        () {
            work();
        },
        b);
    run(
        a,
        () {
            work();
        },
        b,
    );
    items := Item.[
        .{ name = "a", size = 1 },
        .{ name = "b", size = 2 },
    ];
    text := print_it("one",
        #string END
line one
END,
        2);
}

callback :: (cb: (int) -> int,
    n: int) {}
