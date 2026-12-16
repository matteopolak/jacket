// A loaded file's file-scope module import is not visible to the loading file.
#import "Basic";
#load "support/named-private-file.jai";

main :: () {
    path, ok := File.get_absolute_path(".");
    assert(ok);
    free(path);
}

//= stderr
//| private-import-in-loaded-file.jai:6:17: error[unknown-identifier]: unknown identifier `File`
//|         path, ok := File.get_absolute_path(".");
//|                     ^^^^
//| help: `File` is the name of a module: import it under that name with `File :: #import "File";`
//| help: other modules that declare `File`: `File`
//|
