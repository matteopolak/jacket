// Comments stay, and a list with a comment in it is not joined.
main :: () {
    f(a, // first
      b);
    f(a,
      // between
      b);
    f(a, /* inline */ b,
      c);
    f(
        a,
        b, /* last */
    );
    f(
        a, // first
        // above b
        b,
        // after b
    );
    f(
        a,
        b, // last
    );
    list := int.[
        1, 2, // row one
        3, 4, // row two
    ];
    nested(a,
           // note
           g(
               b,
               c,
           ),
           d);
}
