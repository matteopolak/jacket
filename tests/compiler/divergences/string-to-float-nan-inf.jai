// string_to_float64 reads "nan", "inf" and "infinity" in any case, with an optional sign: IEEE 754
// requires decimal to binary conversion to accept these spellings.

#import "Basic";
#import "Math";

main :: () {
    n, ok_n := string_to_float64("nan");
    i, ok_i := string_to_float64("inf");
    m, ok_m := string_to_float64("-Infinity");

    print("nan: value=% ok=% (want NaN true)\n", n, ok_n);
    print("inf: value=% ok=% (want inf true)\n", i, ok_i);
    print("-Infinity: value=% ok=% (want -inf true)\n", m, ok_m);
    assert(ok_n && n != n);
    assert(ok_i && i == FLOAT64_INFINITY);
    assert(ok_m && m == -FLOAT64_INFINITY);
    print("ok\n");
}
