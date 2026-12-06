// Inserted code stays statically typed: a string given to an s64 is a mismatch.
#import "Basic";

main :: () {
    #insert "value: s64 = \"text\";";
    print("%\n", value);
}
