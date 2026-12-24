// Extensions/Storage in the browser: the page keeps what is saved in IndexedDB, under the space it
// names. The argument picks what to do.
#import "Basic";
Storage :: #import "Extensions/Storage"(NAME = "browser-test");
Other :: #import "Extensions/Storage"(NAME = "browser-test-other");

show :: () {
    names, listed := Storage.list();

    print("list % %", listed, names.count);
    for names print(" %", it);

    print("\n");
    Storage.free_names(names);

    bytes, error := Storage.load("saves/slot");

    print("slot % % %\n", error, bytes.count, cast(string) bytes == "one\0\xff");
    array_free(bytes);

    _, other := Other.load("saves/slot");

    print("other program %\n", other);
}

main :: () {
    args := get_command_line_arguments();

    if args[1] == {
        case "write";
            data := "one\0\xff";

            print("save %\n", Storage.save("saves/slot", cast([] u8) data));
            print("save %\n", Storage.save("a", cast([] u8) "a"));
            print("under a save %\n", Storage.save("a/b", .[]));
            print("over a folder %\n", Storage.save("saves", .[]));
            print("bad %\n", Storage.save("../x", .[]));
            show();
        case "read";
            show();
        case "delete";
            print("delete % % %\n", Storage.delete("saves/slot"), Storage.delete("a"), Storage.delete("a"));
            show();
        case "fill";
            big: [4096] u8;

            print("big %\n", Storage.save("big", big));
            print("small %\n", Storage.save("small", cast([] u8) "x"));
            names, error := Storage.list();

            print("list % %\n", error, names.count);
            Storage.free_names(names);
    }
}

// Ours: the browser target's storage through Extensions/Storage
