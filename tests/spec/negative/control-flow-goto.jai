// The language has no goto.
#import "Basic";

main :: () {
    goto done;
    print("skipped\n");
    done:
}
