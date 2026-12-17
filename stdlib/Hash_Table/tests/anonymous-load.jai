#import "Basic";
#load "table-scope/anonymous-file.jai";

main :: () {
    path, ok := get_absolute_path(".");
    assert(ok && path.count > 0);
    free(path);
    print("ok\n");
}

// Ours: how jaic loads anonymous modules
//= stdout
//| ok
