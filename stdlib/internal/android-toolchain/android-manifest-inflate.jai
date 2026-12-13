#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

#scope_export
// Inflates the raw DEFLATE stream `compressed` into exactly `expected_size` bytes.
// Returns true and the bytes (the caller frees them), or false and an empty string when the stream is invalid,
// its inflated size differs from `expected_size`, or `expected_size` is 0.
inflate_exactly :: (compressed: string, expected_size: u32) -> bool, string {
    if compressed.count > 0xffffffff || expected_size == 0 return false, "";

    output, error := Deflate.inflate(cast([] u8) compressed, .RAW, .{ max_output = expected_size });
    if error.kind != .NONE return false, "";

    if output.count != expected_size {
        free(output.data);
        return false, "";
    }

    return true, string.{ output.count, output.data };
}
