// copy_file of a file onto itself fails and leaves the file as it was. Opening the destination for
// writing would otherwise empty the source before anything is read.

#import "Basic";
#import "File";
#import "File_Utilities";

main :: () {
    path := "copy-file-onto-itself.tmp";

    assert(write_entire_file(path, "contents"));
    defer file_delete(path);
    copied := copy_file(path, path);
    text, read_ok := read_entire_file(path);

    print("copy_file(path, path) = % (want false)\n", copied);
    print("file afterwards = \"%\" (want \"contents\")\n", text);
    assert(!copied);
    assert(read_ok && text == "contents");
    print("ok\n");
}
