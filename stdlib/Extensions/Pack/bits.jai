// Writing and reading values of any bit width, for network snapshots and save files. Bits fill
// each byte from the lowest bit up, and a value's lowest bit goes first, so the first value written
// sits in the low bits of byte 0. For byte order of whole integers use `byte_swap` from
// `Bit_Operations`.

// ---- Writing ----

// Collects bits into bytes. Make one with `Bit_Writer.{}`, call [write_bits] and the other `write_`
// procedures, then take [bit_writer_bytes]. The bytes are owned by `bytes` and freed with
// [free_bit_writer].
//
// ```jai
// w: Bit_Writer;
// write_bits(*w, 5, 3); // 101
// write_bits(*w, 17, 5); // 10001
// assert(w.bit_count == 8 && w.bytes[0] == 141);
// free_bit_writer(*w);
// ```
Bit_Writer :: struct {
    bytes: [..] u8;
    bit_count: s64;
}

// Appends the low `count` bits of `value` (0 to 64). Bits of `value` above `count` are ignored.
//
// ```jai
// w: Bit_Writer;
// write_bits(*w, 0xabc, 12);
// write_bits(*w, 1, 1);
// assert(w.bit_count == 13 && w.bytes.count == 2 && w.bytes[0] == 0xbc);
// free_bit_writer(*w);
// ```
write_bits :: (w: *Bit_Writer, value: u64, count: s64) {
    remaining := count;
    rest := value;

    while remaining > 0 {
        used := w.bit_count % 8;
        if used == 0 array_add(*w.bytes, 0);

        take := min(8 - used, remaining);
        one: u64 = 1;
        mask: u64 = (one << cast(u64) take) - 1;
        chunk := cast(u8) (rest & mask);
        shift := cast(u8) used;

        w.bytes[w.bytes.count - 1] |= chunk << shift;
        rest >>= cast(u64) take;
        remaining -= take;
        w.bit_count += take;
    }
}

// Appends one bit.
//
// ```jai
// w: Bit_Writer;
// write_bool(*w, true);
// write_bool(*w, false);
// write_bool(*w, true);
// assert(w.bytes[0] == 5);
// free_bit_writer(*w);
// ```
write_bool :: (w: *Bit_Writer, value: bool) {
    bit: u64 = ifx value then 1 else 0;
    write_bits(w, bit, 1);
}

// Appends `x`, clamped to `low` to `high`, as one of `2^bits` evenly spaced levels (`bits` 1 to 32).
// The stored value is the nearest level, so [read_quantized] is off by at most half a level,
// `(high - low) / (2^bits - 1) / 2`. NaN is stored as level 0.
//
// ```jai
// w: Bit_Writer;
// write_quantized(*w, 0.5, 0, 1, 8);
// assert(w.bytes[0] == 128);
// free_bit_writer(*w);
// ```
write_quantized :: (w: *Bit_Writer, x: float32, low: float32, high: float32, bits: s64) {
    write_bits(w, quantize(x, low, high, bits), bits);
}

// Pads the last byte with zero bits so the next write starts on a byte boundary.
//
// ```jai
// w: Bit_Writer;
// write_bits(*w, 1, 3);
// align_to_byte(*w);
// assert(w.bit_count == 8);
// free_bit_writer(*w);
// ```
align_to_byte :: (w: *Bit_Writer) {
    w.bit_count = (w.bit_count + 7) / 8 * 8;
}

// The bytes written so far, the last one padded with zero bits. Valid until the next write.
//
// ```jai
// w: Bit_Writer;
// write_bits(*w, 0x3ff, 10);
// bytes := bit_writer_bytes(*w);
// assert(bytes.count == 2 && bytes[0] == 0xff && bytes[1] == 0x03);
// free_bit_writer(*w);
// ```
bit_writer_bytes :: (w: *Bit_Writer) -> [] u8 {
    return w.bytes;
}

// Frees the bytes and resets the writer.
//
// ```jai
// w: Bit_Writer;
// write_bits(*w, 1, 1);
// free_bit_writer(*w);
// assert(w.bit_count == 0 && w.bytes.count == 0);
// ```
free_bit_writer :: (w: *Bit_Writer) {
    array_reset(*w.bytes);
    w.bit_count = 0;
}

// ---- Reading ----

// Reads bits back in the order [Bit_Writer] wrote them. `bytes` is the data and `position` the
// number of bits consumed. Reading past the end returns zero bits and sets `overrun`.
//
// ```jai
// data := u8.[141];
// r := Bit_Reader.{ bytes = data };
// assert(read_bits(*r, 3) == 5 && read_bits(*r, 5) == 17 && !r.overrun);
// ```
Bit_Reader :: struct {
    bytes: [] u8;
    position: s64;
    overrun: bool;
}

// Reads `count` bits (0 to 64) as an unsigned value.
//
// ```jai
// data := u8.[0xbc, 0x0a];
// r := Bit_Reader.{ bytes = data };
// assert(read_bits(*r, 12) == 0xabc);
// assert(read_bits(*r, 12) == 0 && r.overrun); // only 4 bits were left
// ```
read_bits :: (r: *Bit_Reader, count: s64) -> u64 {
    result: u64 = 0;
    got: s64 = 0;

    while got < count {
        index := r.position / 8;

        if index >= r.bytes.count {
            r.overrun = true;
            r.position += count - got;
            return result;
        }

        used := r.position % 8;
        take := min(8 - used, count - got);
        one: u64 = 1;
        mask: u64 = (one << cast(u64) take) - 1;
        chunk := (cast(u64) r.bytes[index] >> cast(u64) used) & mask;

        result |= chunk << cast(u64) got;
        got += take;
        r.position += take;
    }

    return result;
}

// Reads one bit.
//
// ```jai
// data := u8.[5];
// r := Bit_Reader.{ bytes = data };
// assert(read_bool(*r) && !read_bool(*r) && read_bool(*r));
// ```
read_bool :: (r: *Bit_Reader) -> bool {
    return read_bits(r, 1) != 0;
}

// Reads a value written by [write_quantized] with the same `low`, `high` and `bits`.
//
// ```jai
// w: Bit_Writer;
// write_quantized(*w, -3.2, -10, 10, 12);
// r := Bit_Reader.{ bytes = bit_writer_bytes(*w) };
// v := read_quantized(*r, -10, 10, 12);
// assert(Math.abs(v - -3.2) <= 20.0 / 4095 / 2 + 1.0e-6);
// free_bit_writer(*w);
// ```
read_quantized :: (r: *Bit_Reader, low: float32, high: float32, bits: s64) -> float32 {
    return dequantize(read_bits(r, bits), low, high, bits);
}

// Skips to the next byte boundary.
//
// ```jai
// data := u8.[0xff, 0x01];
// r := Bit_Reader.{ bytes = data };
// read_bits(*r, 3);
// skip_to_byte(*r);
// assert(read_bits(*r, 8) == 1);
// ```
skip_to_byte :: (r: *Bit_Reader) {
    r.position = (r.position + 7) / 8 * 8;
}

// ---- Quantizing ----

// The level number of `x` among `2^bits` evenly spaced levels from `low` to `high`: 0 for `low`,
// `2^bits - 1` for `high`. `x` is clamped, and NaN gives 0. Ties round up. `bits` of 0 or less
// leave one level, 0, as a 0-bit [write_bits] stores; more than 64 count as 64. Bounds that are
// NaN or infinite give 0.
//
// ```jai
// assert(quantize(0.0, 0, 1, 8) == 0);
// assert(quantize(1.0, 0, 1, 8) == 255);
// assert(quantize(5.0, 0, 1, 8) == 255);
// assert(quantize(0.0, -1, 1, 3) == 4); // 3.5 rounds up
// assert(quantize(1.0, 0, 1, 64) == 0xffff_ffff_ffff_ffff);
// ```
quantize :: (x: float32, low: float32, high: float32, bits: s64) -> u64 {
    top := top_level(bits);

    if x <= low || x != x return 0;
    if x >= high return top;

    t := (cast(float64) x - cast(float64) low) / (cast(float64) high - cast(float64) low);
    if t <= 0 || t != t return 0; // also a NaN `t`, from a NaN or infinite bound
    if t >= 1 return top;

    // Below 1, `t * top` stays under 2^64 even when `top` rounds up to it as a float64.
    return cast(u64) Math.floor(t * cast(float64) top + 0.5);
}

// The value at level `level` of `2^bits` evenly spaced levels from `low` to `high`. `bits` of 0
// or less leave the one level `low`; more than 64 count as 64.
//
// ```jai
// assert(dequantize(255, 0, 1, 8) == 1.0);
// assert(dequantize(0, -2, 2, 4) == -2.0);
// assert(dequantize(0, -2, 3, 0) == -2.0);
// ```
dequantize :: (level: u64, low: float32, high: float32, bits: s64) -> float32 {
    top := top_level(bits);
    if top == 0 return low;

    t := cast(float64) level / cast(float64) top;
    return cast(float32) (cast(float64) low + t * (cast(float64) high - cast(float64) low));
}

#scope_file

// The highest level number of `bits` bits, with `bits` limited to 0 to 64.
top_level :: (bits: s64) -> u64 {
    if bits <= 0 return 0;
    if bits >= 64 return 0xffff_ffff_ffff_ffff;
    one: u64 = 1;
    return (one << cast(u64) bits) - 1;
}
