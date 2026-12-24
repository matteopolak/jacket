// ICO: palette (1, 4 and 8 bit) and BI_BITFIELDS entries from generate_ico_cases.py, and the
// fall back to another size when the largest entry cannot be decoded.

#import "Basic";
#import "Extensions/Image";
#load "helpers/common.jai";
Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";
CT :: #import "Extensions/Testing";

#insert #run,host Env_Output_File.read_entire_file(Env_Output.output_path("image-conformance/ico_cases.jai"));

main :: () {
    for case: ICO_CASES {
        data := bytes_of(case .ico);
        image: Image;
        error: Image_Error;

        if case .entry < 0 image, error = decode_ico(data);
        else image, error = decode_ico_entry(data, case .entry);

        defer free(*image);

        if case .expected.count == 0 {
            check(error.kind != .NONE, case .name);
            check(image.pixels.count == 0, case .name);
            continue;
        }

        check(error.kind == .NONE, case .name);

        if error.kind != .NONE {
            print("  %: %\n", case .name, error_text(error));
            continue;
        }

        check(image.width == case .width && image.height == case .height && image.format == .RGBA8, case .name);
        check(same_bytes(image.pixels, bytes_of(case .expected)), case .name);
    }

    _, error := decode_ico_entry(bytes_of(ICO_CASES[0].ico), 3);

    check(error.kind == .CORRUPT, "entry past the end");

    // Every prefix of every file fails or decodes; none may read out of range.
    for case: ICO_CASES for length : 0..case .ico.count - 1 {
        if !CT.sampled_cut(length, case .ico.count) continue;

        image, _ := decode_ico(bytes_of(.{ length, case .ico.data }));

        free(*image);
    }

    // A 56-byte header cut after the three colour masks, before the alpha mask it promises.
    cut: [..] u8;

    put :: (a: *[..] u8, v: s64, n: int) {
        for 0..n - 1 array_add(a, cast,trunc(u8) (v >> (8 * it)));
    }

    put(*cut, 0, 2);
    put(*cut, 1, 2);
    put(*cut, 1, 2);
    put(*cut, 0x0000_0101, 4);
    put(*cut, 1, 2);
    put(*cut, 32, 2);
    put(*cut, 52, 4);
    put(*cut, 22, 4);
    put(*cut, 56, 4);
    put(*cut, 1, 4);
    put(*cut, 2, 4);
    put(*cut, 1, 2);
    put(*cut, 32, 2);
    put(*cut, 3, 4);

    for 0..4 put(*cut, 0, 4);

    put(*cut, 0x00ff_0000, 4);
    put(*cut, 0x0000_ff00, 4);
    put(*cut, 0x0000_00ff, 4);
    _, cut_failure := decode_ico(cut);

    check(cut_failure.kind != .NONE, "a DIB header cut before its alpha mask is an error");
    array_free(cut);

    finish();
}

//= exit 0
