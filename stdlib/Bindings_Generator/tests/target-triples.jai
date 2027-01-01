// test: only(.LINUX,.MACOS)
// The triple in extra_clang_arguments reaches clang, which decides pointer width and layout.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

#load "targets/generate-layout.jai";

main :: () {
    push_context {
        context.logger = capture;

        // 32-bit x86: `size_t` is 4 bytes, `long long` is 4-aligned, so the struct is 24 bytes.
        i686 := generate(.["--target=i686-linux-gnu"]);

        assert(i686 != "" && errors.count == 0);
        assert(contains(i686, "count: u32;"));
        assert(contains(i686, "#assert(size_of(Mixed) == 24);"));
        assert(contains(i686, "#assert(offset_of(Mixed, \"wide\") == 4);"));
        assert(contains(i686, "#assert(offset_of(Mixed, \"pointer\") == 12);"));
        assert(contains(i686, "#assert(size_of(Names) == 20);"));

        // `-target <triple>` spelled as two arguments is the same request.
        spaced := generate(.["-target", "i686-linux-gnu"]);

        assert(spaced == i686);

        // A freestanding 32-bit target: Cortex-M has an 8-aligned `long long`.
        thumb := generate(.["--target=thumbv7em-none-eabihf"]);

        assert(thumb != "" && contains(thumb, "count: u32;"));
        assert(contains(thumb, "#assert(size_of(Mixed) == 32);"));

        // The default follows `os` and `cpu`: 64-bit here.
        native := generate(.[]);

        assert(native != "" && contains(native, "count: u64;"));
        assert(contains(native, "#assert(size_of(Mixed) == 40);"));

        // A triple clang rejects is clang's error, not ours.
        errors.count = 0;
        rejected := generate(.["--target=bogus-triple"]);
        found := false;

        assert(rejected == "");
        for message: errors if contains(message, "unknown target triple 'bogus-triple'") found = true;

        assert(found);
    }

    print("target triples passed\n");
}

// Ours: generator behaviour for target triples
//= exit 0
