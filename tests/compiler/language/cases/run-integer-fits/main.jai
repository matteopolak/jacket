#import "Basic";

Slot :: struct {
    offset: u32;
}

measure :: () -> s64 {
    return 12;
}

main :: () {
    slot := Slot.{ offset = #run measure() };
    assert(slot.offset == 12, "a #run integer takes the field's integer type when it fits");
    print("ok\n");
}
// Cites: [@hn-2022-11-23-porting-58k-lines-d-c-jai-33722903], [@jblow-stream-2021-05-25-editing-text-files-2, 1:03:16]
