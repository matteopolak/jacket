#import "Basic";

statements :: () -> string {
    return "a := 10;\nb := a + 1;\n";
}

GENERATED :: #run -> s64 {
    x := 1;
    #insert #run statements();
    return x + b;
}

main :: () {
    print("%\n", GENERATED);
}
