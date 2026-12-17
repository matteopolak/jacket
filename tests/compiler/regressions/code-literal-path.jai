// `#code` takes a dotted path with a string-literal member.
f :: (c: Code) #expand {}

main :: () {
    f(#code a.b."c");
}
// Cites: [@valigo-2025-10-28-even-amazon-cant-lay-me-off, 2:11:30], [@jblow-stream-2019-09-04-compiler-pro-gramming-o2cilbogtxs, 2:02:26]
