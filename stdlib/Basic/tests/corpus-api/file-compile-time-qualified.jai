#import "Basic";
F :: #import "File";

#run,host {
    path, ok := F.get_absolute_path(".");
    assert(ok);
    free(path);
}

main :: () {
    print("ok\n");
}

//= stdout
//| ok
//= stderr
