// Ours: keys the target type has no field for count against `max_depth` as they do in `parse_toml`.
#import "Basic";
#import "Extensions/Toml";

E :: struct {}

main :: () {
    for string.["a = 1\n", "a.b.c.d = 1\n", "[a.b]\nc.d = 1\n", "[a.b.c.d]\n", "[[a.b]]\nc.d = 1\n", "[[a.b.c]]\n", "a = {b.c.d = 1}\n", "a = {b={c={}}}\n", "a = {b={c={d=1}}}\n",
        "a = [[[1]]]\n", "a = [{b = 1}]\n", "[a]\nb = [{c.d = 1}]\n", "a.b = {c.d = 1}\n", "[a.b]\n"] {
        for d: 1..6 {
            o: Toml_Options;
            o.max_depth = d;
            _, x := parse_toml(it, o);
            _, y := from_toml(E, it, o);

            assert(x.kind == y.kind, "% at %: parse_toml %, from_toml %", it, d, x.kind, y.kind);
        }
    }
}
