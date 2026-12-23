// The names Extensions/Storage accepts are the same on every platform; a refused one saves nothing.
#import "Basic";
Storage :: #import "Extensions/Storage"(NAME = "storage-test-names");

main :: () {
    for string.["a", "saves/slot 1.json", ".hidden", "a.b.c", "héllo", "con1", "console", "x.parts", "x.part1234"] {
        assert(Storage.is_storage_name(it), "% is a storage name", it);
    }

    component: [201] u8;
    for *component it.* = #char "a";

    for string.["", "/a", "a/", "a//b", "..", "a/..", ".", "a/./b", "C:x", "a\\b", "a\0b", "a\nb", "a<b", "a|b", "a*",
                "trailing.", "trailing ", "NUL", "nul.txt", "sub/LPT1", "\xff", "x.part0123456789ab",
                cast(string) component] {
        assert(!Storage.is_storage_name(it), "% is refused", it);
        assert(Storage.save(it, .[]) == .BAD_NAME);
        assert(Storage.delete(it) == .BAD_NAME);
        _, error := Storage.load(it);

        assert(error == .BAD_NAME);
    }

    print("ok\n");
}

//= stdout
//| ok
