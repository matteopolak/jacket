// Lines that continue an item keep their offset from the item's first line.
main :: () {
    f(
        a,
        ifx ready
               then 1
               else 2,
        c,
    );
    f(a, total +
         extra,
      c);
    values := int.[
        ifx ready
            then 1
            else 2, 3,
        4,
    ];
    named := Config.{
        size = ifx ready
                   then 1
                   else 2,
        mode = .FAST,
    };
}

// jaifmt: off
kept(a,
        b,);
// jaifmt: on

after(
    a,
    b,
);
