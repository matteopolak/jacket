// A leading dot starts a hidden file's name, not an extension, so get_basename_and_path keeps it.

#import "Basic";
#import "Compiler";

main :: () {
    b, p := get_basename_and_path(".hidden"); // no extension to strip
    b2, p2 := get_basename_and_path("dir/.hidden");
    b3, p3 := get_basename_and_path("dir/a.tar.gz"); // only the last extension goes

    print(".hidden: basename='%' path='%' (want '.hidden' '')\n", b, p);
    print("dir/.hidden: basename='%' path='%' (want '.hidden' 'dir/')\n", b2, p2);
    print("dir/a.tar.gz: basename='%' path='%' (want 'a.tar' 'dir/')\n", b3, p3);
    assert(b == ".hidden");
    assert(p == "");
    assert(b2 == ".hidden");
    assert(p2 == "dir/");
    assert(b3 == "a.tar");
    print("ok\n");
}
