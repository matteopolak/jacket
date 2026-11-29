// Inflates a raw DEFLATE ZIP entry with the standard library's own decoder, so no system zlib is
// needed. `Deflate` is the module-scope import in internal/archive/android-zip-wire.jai.
#scope_module

am_inflate :: (compressed: string, expected: u32) -> bool, string {
    if compressed.count > 0xffffffff || expected == 0 return false, "";

    output, ok := Deflate.inflate_complete(cast([] u8) compressed, .RAW, expected);
    if !ok return false, "";

    if output.count != expected {
        free(output.data);
        return false, "";
    }

    return true, string.{ output.count, output.data };
}

#import "Basic";
