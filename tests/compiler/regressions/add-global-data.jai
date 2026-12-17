#import "Basic";
#import "Compiler";

main :: () {
    data :: #run add_global_data(xx "GIF89a-bytes", .READ_ONLY);
    assert(data.count == 12 && data[0] == #char "G" && data[11] == #char "s");
    print("ok\n");
}
// Cites: [@jblow-stream-2023-09-12-super-morning-o-bros, 0:37:04], [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 2:18:39]
