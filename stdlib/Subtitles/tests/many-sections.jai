// Ours: finding a duplicate section name does not look through every section read before it.
#import "Basic";
S :: #import "Subtitles";

SECTIONS :: 200_000;

main :: () {
    builder: String_Builder;

    append(*builder, "[1]\n");
    for 1..SECTIONS print_to_builder(*builder, ":s%\n", it);

    script := builder_to_string(*builder);

    defer free(script);
    ok, subtitles := S.parse_subtitles(script, "many");

    assert(ok && subtitles.all_sections.count == SECTIONS);
    S.release_subtitles(*subtitles);

    append(*builder, "[1]\n: a\n: b\n: a\n");
    repeated := builder_to_string(*builder);

    defer free(repeated);
    context.logger = (message: string, data: *void, info: Log_Info) {};
    repeated_ok, _ := S.parse_subtitles(repeated, "repeated");

    assert(!repeated_ok);
    print("ok\n");
}

//= stdout
//| ok
