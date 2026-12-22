// Byte-level reading and writing in the protobuf wire format: varints, zigzag, fixed-width words
// and length-delimited blocks. Everything in the network layer builds on these, so the bytes
// Net produces are real protobuf that any decoder of the matching schema can read.

// Protobuf wire types.
Wire_Type :: enum u8 {
    VARINT :: 0;
    FIXED64 :: 1;
    LENGTH :: 2;
    FIXED32 :: 5;
}

// The largest field number protobuf allows.
MAX_FIELD_NUMBER :: (1 << 29) - 1;

// Appends bytes to a growing buffer.
Byte_Writer :: struct {
    data: [..] u8;
}

// Empties the writer but keeps its memory, so a buffer can be reused every frame.
reset :: (w: *Byte_Writer) {
    w.data.count = 0;
}

// Appends one byte.
put_u8 :: inline (w: *Byte_Writer, value: u8) {
    array_add(*w.data, value);
}

// Appends raw bytes.
put_bytes :: (w: *Byte_Writer, bytes: [] u8) {
    if !bytes.count return;
    old := w.data.count;
    array_resize(*w.data, old + bytes.count, initialize = false);
    memcpy(w.data.data + old, bytes.data, bytes.count);
}

// Appends a base-128 varint.
put_varint :: (w: *Byte_Writer, value: u64) {
    v := value;

    while v >= 0x80 {
        put_u8(w, cast,trunc(u8) (v | 0x80));
        v >>= 7;
    }

    put_u8(w, cast,trunc(u8) v);
}

// Zigzag form of a signed integer: small magnitudes stay small on the wire.
zigzag :: inline (value: s64) -> u64 {
    return cast,no_check(u64) ((value << 1) ^ (value >> 63));
}

// Inverse of `zigzag`.
unzigzag :: inline (value: u64) -> s64 {
    half := cast(s64) (value >> 1);
    sign := -(cast(s64) (value & 1));
    return half ^ sign;
}

// Appends a zigzag-encoded signed varint.
put_svarint :: inline (w: *Byte_Writer, value: s64) {
    put_varint(w, zigzag(value));
}

// Appends a little-endian 32-bit word.
put_fixed32 :: (w: *Byte_Writer, value: u32) {
    for 0..3 put_u8(w, cast,trunc(u8) (value >> cast(u32) (it * 8)));
}

// Appends a little-endian 64-bit word.
put_fixed64 :: (w: *Byte_Writer, value: u64) {
    for 0..7 put_u8(w, cast,trunc(u8) (value >> cast(u64) (it * 8)));
}

// Appends a field tag: `number << 3 | wire type`.
put_tag :: inline (w: *Byte_Writer, number: u32, type: Wire_Type) {
    put_varint(w, ((cast(u64) number) << 3) | cast(u64) type);
}

// Appends a length-delimited field.
put_length_field :: (w: *Byte_Writer, number: u32, bytes: [] u8) {
    put_tag(w, number, .LENGTH);
    put_varint(w, cast(u64) bytes.count);
    put_bytes(w, bytes);
}

// Appends a varint field.
put_varint_field :: inline (w: *Byte_Writer, number: u32, value: u64) {
    put_tag(w, number, .VARINT);
    put_varint(w, value);
}

// Appends a `fixed32` field.
put_fixed32_field :: inline (w: *Byte_Writer, number: u32, value: u32) {
    put_tag(w, number, .FIXED32);
    put_fixed32(w, value);
}

// Appends a `fixed64` field.
put_fixed64_field :: inline (w: *Byte_Writer, number: u32, value: u64) {
    put_tag(w, number, .FIXED64);
    put_fixed64(w, value);
}

// Starts a length-delimited block whose size is not known yet: returns the mark to hand to
// `end_block` once the contents have been written.
begin_block :: inline (w: *Byte_Writer) -> s64 {
    return w.data.count;
}

// Closes a block opened with `begin_block` by inserting its length before the contents.
end_block :: (w: *Byte_Writer, mark: s64) {
    length := w.data.count - mark;

    prefix: Byte_Writer;
    prefix.data.allocator = temp;
    put_varint(*prefix, cast(u64) length);

    extra := prefix.data.count;

    array_resize(*w.data, w.data.count + extra, initialize = false);
    if length memcpy(w.data.data + mark + extra, w.data.data + mark, length);

    memcpy(w.data.data + mark, prefix.data.data, extra);
}

// Reads bytes from a buffer. A read past the end sets `failed` and returns zeros, so a decoder can
// run to the end of a damaged packet and check once. The bytes come from the other side, which may be
// hostile: a length or number that cannot be right fails the same way.
Byte_Reader :: struct {
    data: [] u8;
    position: s64;
    failed: bool;
}

// A reader over `bytes`.
reader_of :: (bytes: [] u8) -> Byte_Reader {
    return .{ data = bytes };
}

// Whether unread bytes remain and nothing has failed.
more :: inline (r: *Byte_Reader) -> bool {
    return !r.failed && r.position < r.data.count;
}

// Reads one byte.
get_u8 :: inline (r: *Byte_Reader) -> u8 {
    if r.position >= r.data.count {
        r.failed = true;
        return 0;
    }

    value := r.data[r.position];

    r.position += 1;

    return value;
}

// Reads a varint.
get_varint :: (r: *Byte_Reader) -> u64 {
    result: u64;
    shift: u64;

    while shift < 70 {
        byte := get_u8(r);

        if r.failed return 0;

        result |= (cast(u64) (byte & 0x7F)) << shift;
        if byte < 0x80 return result;

        shift += 7;
    }

    r.failed = true;

    return 0;
}

// Reads a varint that must fit 32 bits; a larger one is damage.
get_varint32 :: (r: *Byte_Reader) -> u32 {
    value := get_varint(r);

    if value > 0xFFFF_FFFF {
        r.failed = true;
        return 0;
    }

    return cast(u32) value;
}

// Reads a zigzag-encoded signed varint.
get_svarint :: inline (r: *Byte_Reader) -> s64 {
    return unzigzag(get_varint(r));
}

// Reads a little-endian 16-bit word.
get_u16 :: (r: *Byte_Reader) -> u16 {
    low := cast(u16) get_u8(r);
    high := cast(u16) get_u8(r);
    return low | (high << 8);
}

// Appends a little-endian 16-bit word.
put_u16 :: inline (w: *Byte_Writer, value: u16) {
    put_u8(w, cast,trunc(u8) value);
    put_u8(w, cast,trunc(u8) (value >> 8));
}

// Reads a little-endian 32-bit word.
get_fixed32 :: (r: *Byte_Reader) -> u32 {
    result: u32;
    for 0..3 result |= (cast(u32) get_u8(r)) << cast(u32) (it * 8);
    return result;
}

// Reads a little-endian 64-bit word.
get_fixed64 :: (r: *Byte_Reader) -> u64 {
    result: u64;
    for 0..7 result |= (cast(u64) get_u8(r)) << cast(u64) (it * 8);
    return result;
}

// Reads `count` bytes as a view into the buffer.
get_bytes :: (r: *Byte_Reader, count: s64) -> [] u8 {
    if count < 0 || count > r.data.count - r.position {
        r.failed = true;
        return .[];
    }

    result: [] u8;
    result.data = r.data.data + r.position;
    result.count = count;
    r.position += count;

    return result;
}

// Reads a length-delimited block (the length, then that many bytes).
get_block :: (r: *Byte_Reader) -> [] u8 {
    length := get_varint(r);

    if length > cast(u64) (r.data.count - r.position) {
        r.failed = true;
        return .[];
    }

    return get_bytes(r, cast(s64) length);
}

// Reads a field tag; `number` is 0 when the input is exhausted or damaged.
get_tag :: (r: *Byte_Reader) -> number: u32, type: Wire_Type {
    if !more(r) return 0, .VARINT;

    tag := get_varint(r);
    number := tag >> 3;
    type := cast(Wire_Type) (tag & 7);
    known := type == .VARINT || type == .FIXED64 || type == .LENGTH || type == .FIXED32;

    if number == 0 || number > MAX_FIELD_NUMBER || !known r.failed = true;
    if r.failed return 0, .VARINT;

    return cast(u32) number, type;
}

// Skips the value of a field whose tag was just read.
skip_value :: (r: *Byte_Reader, type: Wire_Type) {
    if #complete type == {
        case .VARINT; get_varint(r);
        case .FIXED64; get_bytes(r, 8);
        case .LENGTH; get_block(r);
        case .FIXED32; get_bytes(r, 4);
    }
}

// The bit pattern of a float.
float_bits :: inline (value: float) -> u32 {
    return <<cast(*u32) *value;
}

// The float with this bit pattern.
bits_float :: inline (bits: u32) -> float {
    return <<cast(*float) *bits;
}

// The bit pattern of a double.
double_bits :: inline (value: float64) -> u64 {
    return <<cast(*u64) *value;
}

// The double with this bit pattern.
bits_double :: inline (bits: u64) -> float64 {
    return <<cast(*float64) *bits;
}

// A 64-bit FNV-1a hash, for schema and name hashes. `seed` chains hashes together.
fnv_hash :: (bytes: [] u8, seed: u64 = 0xCBF2_9CE4_8422_2325) -> u64 {
    h := seed;

    for bytes {
        h ^= cast(u64) it;
        h *= 0x0000_0100_0000_01B3;
    }

    return h;
}

// `fnv_hash` of a string.
fnv_hash :: inline (text: string, seed: u64 = 0xCBF2_9CE4_8422_2325) -> u64 {
    return fnv_hash(cast([] u8) text, seed);
}

// A view of `count` bytes of `bytes` starting at `offset`.
bytes_view :: inline (bytes: [] u8, offset: s64, count: s64) -> [] u8 {
    result: [] u8;
    result.data = bytes.data + offset;
    result.count = count;
    return result;
}
