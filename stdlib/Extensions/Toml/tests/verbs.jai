// The common verbs next to Basic's: free, to_toml, error_text.
#scope_file
#import "Basic";
#import "Extensions/Testing";
#import "Extensions/Toml";

Host :: struct {
    name: string;
    port: int; @toml(default)
}

#scope_export

free_overloads_resolve_to_the_toml_ones :: () {
    host, error := from_toml(Host, "name = 'a'\nport = 80\n");

    require(error.kind == .NONE);
    free(*host, Toml_Decoded);
    expect_equal(host.name.count, 0);

    doc, doc_error := parse_toml("name = 'b'\n");

    require(doc_error.kind == .NONE);
    text, text_error := to_toml(doc.root);

    require(text_error.kind == .NONE);
    expect_equal(text, "name = \"b\"\n");
    free(text);
    free(*doc);
    expect(doc.root == null);
} @test

an_error_renders_on_one_line :: () {
    _, error := parse_toml("enabled = yes\n");

    expect(error.kind == .SYNTAX);
    expect(error_text(error).count > 0);

    _, typed := from_toml(Host, "name = 3\n");

    expect(typed.kind == .TYPE);
    expect(error_text(typed).count > 0);
} @test
