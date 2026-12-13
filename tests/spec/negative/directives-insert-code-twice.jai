// The same declaration inserted twice into one scope declares its name twice.
main :: () {
    declare :: #code count := 1;

    #insert declare;
    #insert declare;
}
