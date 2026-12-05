// The storage of one bucket of a `Bucket_Array`: which of `slots` slots hold an element, and the slots themselves.
Slots :: struct(type: Type, slots: int) {
    occupied: [slots] bool;
    data: [slots] type = ---;
    lowest_maybe_not_occupied: s32;
    bucket_index: u32;
    count := 0;
}
