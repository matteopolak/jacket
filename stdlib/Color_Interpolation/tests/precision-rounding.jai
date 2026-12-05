#import "Basic";
M :: #import "Math";
H :: #import "Float16";

main :: () {
    assert(cast,force(u16) H.float32_to_float16(cast(float32) 1.00048828125) == 0x3c00);
    assert(cast,force(u16) H.float32_to_float16(cast(float32) 1.00146484375) == 0x3c02);
    assert(M.half_to_float(1) == cast(float32) 5.9604644775390625e-8);

    print("explicit precision rounding ok\n");
}
