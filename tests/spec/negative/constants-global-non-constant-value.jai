// A global constant cannot be initialised from a variable.
#import "Basic";

counter := 3;
LIMIT :: counter + 1;

main :: () {
    print("%\n", LIMIT);
}
