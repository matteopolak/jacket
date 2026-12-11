// A note runs to the next whitespace, a separator or an unmatched closing bracket; brackets it
// opens hold whatever they enclose. The compiler reads these as one note each, so the formatter
// must not space them apart.
f :: (x: int)->int { return x; } @tag!=other(arg)
g :: ()   { } @k;
h :: ()   { } @range(1,64)
i :: ($T: Type, $x := true @deprecated ) -> *T { return null; }
j :: ()   { } @note(hello world)
k :: ()   { } @a([x] {y})
