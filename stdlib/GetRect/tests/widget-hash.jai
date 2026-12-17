// test: skip_on(.ANDROID, .WASM, reason = "needs a native window, and Window_Type has no wasm target")
#import "Basic";
G :: #import "GetRect";

main :: () {
    loc := Source_Code_Location.{ "widget-hash", 12, 4 };
    h := G.get_hash(loc, -1);

    assert(h == G.get_hash(loc, -1));
    assert(h != G.get_hash(loc, -2));
    print("widget hash ok\n");
}

// Cites: [@jblow-stream-2021-07-29-harvey-dent-can-we-trust-him-zv5ws7uzja, 4:36:20]
//= stdout
//| widget hash ok
//= exit 0
