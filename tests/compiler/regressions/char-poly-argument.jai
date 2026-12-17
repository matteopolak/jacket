#import "Basic";
#import "String";

kind :: (x: $T) -> string {
    #if T == u8 return "u8";
    else return "other";
}

main :: () {
    assert(kind(#char "a") == "u8");
    assert(kind(97) == "other");
    parts := split("a,b,c", #char ",");

    assert(parts.count == 3 && parts[2] == "c");
    print("ok\n");
}
// Cites: [@jblow-2015-05-08-replacing-printf-part-3, 0:37:42], [@jblow-stream-2022-07-31-value-go-brrrrrrr, 1:43:17]
