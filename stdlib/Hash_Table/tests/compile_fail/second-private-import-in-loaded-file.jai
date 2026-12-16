// A loaded file's file-scope module import is not visible to the loading file.
#import "Basic";
#load "support/named-private-file.jai";

main :: () {
    path, ok := Hidden_File.get_absolute_path(".");
    assert(ok);
    free(path);
}

//= stderr
//| second-private-import-in-loaded-file.jai:6:17: error[unknown-identifier]: unknown identifier `Hidden_File`
//|         path, ok := Hidden_File.get_absolute_path(".");
//|                     ^^^^^^^^^^^
//|
