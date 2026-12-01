// float32_to_float16 rounds to nearest with ties to even, like every IEEE conversion.

#import "Basic";
#import "Float16";

main :: () {
    h := float32_to_float16(1.0 + 1.0 / 2048.0); // 1 + 2^-11: exactly halfway between half 1.0 (15360) and the next half
    n := (cast(*u16) *h).*; // the bits, whatever type holds them

    print("half bits = % (want 15360)\n", n);
    assert(n == 15360); // the even one
    print("ok\n");
}
