#import "Basic";
#import "String";

FOUND :: #run find_index_from_left("a/b/c", #char "/", 2);

main :: () {
    print("%\n", FOUND);
}
