// Free, error_text and an error that owns nothing.
#scope_file
#import "Basic";
#import "Extensions/Testing";
Proto :: #import "Extensions/Protobuf";
Api :: #import "Extensions/Protobuf/Schema"(TEXT = "syntax='proto3'; message M { string text=1; repeated M kids=2; }");

#scope_export

free_releases_a_decoded_message :: () {
    bytes := u8.[10, 2, 104, 105, 18, 4, 10, 2, 111, 107];

    value, error := Proto.decode(Api.M, bytes);

    require(error.kind == .NONE);
    expect_equal(value.kids.count, 1);

    Proto.free(*value, Proto.Protobuf_Decoded);
    expect_equal(value.text.count, 0);
    expect_equal(value.kids.count, 0);

    Proto.free(*value, Proto.Protobuf_Decoded);
} @test

an_error_owns_nothing_and_renders :: () {
    _, error := Proto.decode(Api.M, u8.[10, 5, 104]);

    expect(error.kind == .TRUNCATED);
    expect(Proto.error_text(error).count > 0);
    expect_equal(Proto.error_text(.{}), "no error");
} @test
