// Declaring a macro `#foreign` is an error.
#import "Basic";

mac :: (x: int) #expand #foreign;

main :: () {}
