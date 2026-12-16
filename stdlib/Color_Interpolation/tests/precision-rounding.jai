#import "Basic";
H :: #import "Float16";

main :: () {
    assert(cast,force(u16) H.float32_to_float16(cast(float32) 1.00048828125) == 0x3c00);
    assert(cast,force(u16) H.float32_to_float16(cast(float32) 1.00146484375) == 0x3c02);

    print("explicit precision rounding ok\n");
}

//= stdout
//| explicit precision rounding ok
//= exit 0
