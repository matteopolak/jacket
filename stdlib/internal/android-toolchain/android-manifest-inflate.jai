#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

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
