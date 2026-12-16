// A `#run` that asks the environment: the module cannot be replayed from a cache.
#import "POSIX";

has_home :: #run () -> bool {
    return getenv("HOME") != null;
} ();
