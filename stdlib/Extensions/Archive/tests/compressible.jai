// The default limits read back what the module writes, however well it compresses.
#import "Basic";
A :: #import "Extensions/Archive";

main :: () {
    zeros := NewArray(4 << 20, u8);

    defer array_free(zeros);

    for format: A.Archive_Format.[.ZIP, .TAR_GZIP] {
        bytes, written := A.encode_archive(A.Archive_Item.[.{ name = "z", data = zeros, method = .DEFLATE }], format);

        assert(written.kind == .NONE, "%", written.message);

        archive, read := A.read_archive(bytes);

        assert(read.kind == .NONE, "% %", format, read.message);
        assert(archive.entries.count == 1 && archive.entries[0].size == zeros.count);
        A.free(*archive);
        free(bytes.data);
    }

    print("ok\n");
}

//= stdout
//| ok
