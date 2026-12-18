#import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";
Proto :: #import "Extensions/Protobuf";

Sample :: struct @Replicated {
    hp: float = 100;
    armor: s32;
    name: string;
    slots: [3] u8;
    position: Vec3; @quantize(0.01)
    velocity: Vec3;
    rotation: Quat; @smallest_three
    alive: bool = true;
    score: u64;
    debug_counter: s32; @local
}

// The schema is generated at compile time from the type's reflection data.
Gen :: #import "Extensions/Protobuf/Schema"(TEXT = #run schema_text(.[Sample]));

schema_parses_and_describes_the_type :: (t: *Test) {
    text := schema_text(.[Sample]);

    defer free(text);
    assert(has_text(text, "message Sample {"));
    assert(has_text(text, "float hp = 1;"));
    assert(has_text(text, "repeated uint32 slots = 4;"));
    assert(has_text(text, "Vec3_q100 position = 5;"));
    assert(has_text(text, "fixed32 rotation = 7;"));
    assert(!has_text(text, "debug_counter = "));
} @test

net_bytes_decode_with_the_generated_type :: (t: *Test) {
    sample := Sample.{ hp = 42.5, armor = -7, name = "ada", slots = .[1, 2, 250], position = .{ 1.25, -3.5, 100 }, velocity = .{ 0.5, 0, 0 }, score = 1 << 40 };
    sample.rotation = quat_axis_angle(Vec3.{ 0, 1, 0 }, 1.0);

    w: Byte_Writer;

    defer array_free(w.data);
    encode_struct(*w, codec_for(Sample), cast(*u8) *sample);

    decoded, error := Proto.decode(Gen.Sample, w.data);

    defer Proto.free_protobuf(*decoded);

    assert(error.kind == .NONE);
    assert(decoded.hp == 42.5 && decoded.armor == -7 && decoded.name == "ada");
    assert(decoded.slots.count == 3 && decoded.slots[2] == 250);
    assert(decoded.position != null && decoded.position.x == 125 && decoded.position.y == -350 && decoded.position.z == 10000);
    assert(decoded.velocity != null && decoded.velocity.x == 0.5);
    assert(decoded.score == 1 << 40 && decoded.alive);

    // The reverse: bytes made by the generated encoder decode into the component.
    other := Gen.Sample.{ hp = 3, armor = 9, name = "bob" };
    bytes := Proto.encode(other);

    defer array_free(bytes);
    back: Sample;

    assert(decode_struct(bytes, codec_for(Sample), cast(*u8) *back));
    assert(back.hp == 3 && back.armor == 9 && back.name == "bob");
} @test

round_trip_with_quantization :: (t: *Test) {
    sample := Sample.{ position = .{ 12.345, -0.004, 7.0 }, rotation = normalize_or(quat_axis_angle(Vec3.{ 1, 1, 0 }, 2.0), Quat.IDENTITY) };

    w: Byte_Writer;

    defer array_free(w.data);
    encode_struct(*w, codec_for(Sample), cast(*u8) *sample);

    back: Sample;

    assert(decode_struct(w.data, codec_for(Sample), cast(*u8) *back));
    assert(approx_equal(back.position.x, 12.35, 0.0001));
    assert(approx_equal(back.position.y, 0, 0.0001));
    d := sample.rotation;
    q := back.rotation;

    assert(abs(d.x * q.x + d.y * q.y + d.z * q.z + d.w * q.w) > 0.9999);
    assert(back.debug_counter == 0);
} @test

deltas_carry_only_what_changed :: (t: *Test) {
    codec := codec_for(Sample);
    a := Sample.{ hp = 10, name = "x", position = .{ 1, 2, 3 } };
    b := a;
    b.position.y = 5;

    full: Byte_Writer;
    delta: Byte_Writer;
    nothing: Byte_Writer;

    defer {
        array_free(full.data);
        array_free(delta.data);
        array_free(nothing.data);
    }

    encode_struct(*full, codec, cast(*u8) *b);
    encode_struct(*delta, codec, cast(*u8) *b, cast(*u8) *a);
    encode_struct(*nothing, codec, cast(*u8) *a, cast(*u8) *a);

    assert(nothing.data.count == 0);
    assert(delta.data.count < full.data.count / 2);

    // Applying the delta to the baseline gives the new state.
    c := a;

    assert(decode_struct(delta.data, codec, cast(*u8) *c));
    assert(struct_equal(codec, cast(*u8) *c, cast(*u8) *b));
    assert(c.hp == 10 && c.position.y == 5 && c.position.x == 1);
} @test

smallest_three_is_accurate :: (t: *Test) {
    rng := Prng.{ state = 99 };

    for 1..500 {
        q := normalize_or(Quat.{ next_range(*rng, -1, 1), next_range(*rng, -1, 1), next_range(*rng, -1, 1), next_range(*rng, -1, 1) }, Quat.IDENTITY);
        u := unpack_quaternion(pack_quaternion(q));
        dot_product := q.x * u.x + q.y * u.y + q.z * u.z + q.w * u.w;
        assert(abs(dot_product) > 0.9998, "% vs % -> %", q, u, dot_product);
    }
} @test

varints_and_zigzag :: (t: *Test) {
    w: Byte_Writer;

    defer array_free(w.data);

    values := s64.[0, 1, -1, 63, -64, 64, 300, -300, 1 << 40, -(1 << 40), 0x7FFF_FFFF_FFFF_FFFF];
    for values put_svarint(*w, it);

    put_varint(*w, 0xFFFF_FFFF_FFFF_FFFF);

    r := reader_of(w.data);
    for values assert(get_svarint(*r) == it);

    assert(get_varint(*r) == 0xFFFF_FFFF_FFFF_FFFF);
    assert(!r.failed && !more(*r));

    get_varint(*r);
    assert(r.failed);
} @test

has_text :: (text: string, part: string) -> bool {
    return find_index_from_left(text, part) >= 0;
}
