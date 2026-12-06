// The value of a constant declaration must itself be constant.
#import "Basic";

main :: () {
    runtime := 4;
    LIMIT :: runtime * 2;
    print("%\n", LIMIT);
}
