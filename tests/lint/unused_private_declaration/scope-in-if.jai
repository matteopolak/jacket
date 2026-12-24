// Ours: a scope directive inside an `#if` does not reach past it, so only `kept_private` is
// private to this file.
#import "Basic";

#if true {
    #scope_file
}

visible_elsewhere := 2;

#scope_file

#if false {
    #scope_export
}

kept_private := 3;

main :: () {}
