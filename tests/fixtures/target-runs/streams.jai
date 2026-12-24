#import "Basic";
#import "POSIX";

check :: () -> bool {
    assert(fileno(stdin) == 0 && fileno(stdout) == 1 && fileno(stderr) == 2);
    assert(fflush(stdout) == 0);
    print("streams ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}
