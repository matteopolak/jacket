#import "Basic";

run :: () -> int {
    return helper(2);
}

#scope_file

helper :: (n: int) -> int {
    return n * 2;
}

#scope_export

main :: () {
    print("%\n", run());
}
