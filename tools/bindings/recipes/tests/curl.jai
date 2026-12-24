// Run by tools/bindings/recipe_tests.py for each tested version of the `curl` recipe.
// Reads this file through the system's libcurl, whatever version that is. Windows has no libcurl of its own, so there only
// the declarations are checked.

#import "Basic";
#import "Extensions/Bindings/Curl";

Size :: #ifx size_of(*void) == 8 then u64 else u32;

#assert size_of(curl_blob) == 3 * size_of(*void);
#assert size_of(curl_off_t) == 8;
#assert size_of(curl_sockaddr) == 4 * size_of(s32) + 16;

received: String_Builder;

receive :: (data: *u8, size: Size, count: Size, user: *void) -> Size #c_call {
    push_context,defer_pop;

    append(*received, data, xx (size * count));

    return size * count;
}

main :: () {
    print("version %\n", LIBCURL_VERSION);

    #if OS != .WINDOWS {
        #import "File";
        #import "String";

        assert(curl_global_init(CURL_GLOBAL_DEFAULT) == .OK);
        easy := curl_easy_init();

        assert(easy != null);

        url := tprint("file://%/main.jai\0", get_working_directory());

        assert(curl_easy_setopt(easy, .URL, url.data) == .OK);
        assert(curl_easy_setopt(easy, .WRITEFUNCTION, receive) == .OK);
        code := curl_easy_perform(easy);

        assert(code == .OK, "%", to_string(curl_easy_strerror(code)));

        text := builder_to_string(*received);

        assert(begins_with(text, "// Run by"));

        running: s32 = 1;
        multi := curl_multi_init();

        assert(curl_multi_perform(multi, *running) == .OK && running == 0);
        curl_multi_cleanup(multi);
        curl_easy_cleanup(easy);
        curl_global_cleanup();
    }

    print("ok\n");
}
