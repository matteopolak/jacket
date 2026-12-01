// formatFloat with mode .SHORTEST prints the fewest digits that read back as the same float64.

#import "Basic";

main :: () {
    s := tprint("%", formatFloat(0.1234567891, mode = .SHORTEST));
    print("got \"%\" (want \"0.1234567891\")\n", s);
    assert(s == "0.1234567891"); // all ten digits are needed to read back the same value
    print("ok\n");
}
