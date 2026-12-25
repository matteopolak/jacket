// The standard library's `Curl` is the version the project adds, not the default one.

#import "Basic";
#import "Curl";

Library :: #import "Extensions/Bindings/Curl";

main :: () {
    #assert LIBCURL_VERSION == Library.LIBCURL_VERSION;
    #assert type_of(curl_easy_init) == type_of(Library.curl_easy_init);

    print("version %\nok\n", LIBCURL_VERSION);
}

// Ours: checks our own recipes
