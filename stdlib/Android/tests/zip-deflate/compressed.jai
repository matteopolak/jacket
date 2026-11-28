// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// A `.DEFLATE` entry holds compressed data that inflates back to the input.
#import "Basic";
A :: #import "Android/Toolchain";
D :: #import "Extensions/Deflate";

main :: () {
    text: String_Builder;
    for 1..200 print_to_builder(*text, "line % of a repetitive manifest\n", it % 7);

    input := builder_to_string(*text);

    w: A.Zip_Writer;

    A.zip_init_writer(*w);
    assert(A.zip_add_file_from_memory(*w, input, "text.txt", .DEFLATE));
    assert(A.zip_add_file_from_memory(*w, "", "empty.txt", .DEFLATE));
    assert(w.zip_file_infos.count == 2);

    entry := w.zip_file_infos[0];

    assert(entry.compression_method == .DEFLATE && entry.uncompressed_size == cast(u32) input.count);
    assert(entry.compressed_size < entry.uncompressed_size / 4, "compressed % of % bytes", entry.compressed_size, entry.uncompressed_size);

    zip_file := builder_to_string(*w.builder);
    // The data follows the 30-byte local header and the name.
    data := string.{ entry.compressed_size, zip_file.data + entry.offset + 30 + "text.txt".count };
    inflated, ok := D.inflate(cast([] u8) data, .RAW);

    assert(ok && cast(string) inflated == input);

    empty := w.zip_file_infos[1];
    empty_data := string.{ empty.compressed_size, zip_file.data + empty.offset + 30 + "empty.txt".count };
    nothing, empty_ok := D.inflate(cast([] u8) empty_data, .RAW);

    assert(empty_ok && nothing.count == 0);
    print("ok\n");
}
