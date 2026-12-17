#import "Basic";
U :: #import "Unicode";
Limits :: #import "internal/codecs/utf8-limits";
A :: #import "Adpcm";
B :: #import "Bit_Array";
#import "Bit_Array";

#assert is_constant(A.step_table);

main :: () {
    #assert type_of(Limits.LEAD_BYTE_PAYLOAD_MASKS) == [6] u8;
    assert(Limits.LEAD_BYTE_PAYLOAD_MASKS.count == 6 && Limits.LEAD_BYTE_PAYLOAD_MASKS[0] == 0x7f && Limits.LEAD_BYTE_PAYLOAD_MASKS[5] == 1);
    #assert !#exists(A.nChannels);
    #assert !#exists(A.nBlockAlign);
    #assert !#exists(A.wSamplesPerBlock);
    #assert !#exists(A.sample);
    #assert !#exists(A.index);
    codes: [4] u32 = .[0x41, 0xa2, 0x20ac, 0x1f642];
    for code: codes {
        encoded := U.character_utf32_to_utf8(code);
        decoded, count, status := U.character_utf8_to_utf32(encoded.data, encoded.count, true);
        assert(status == .CONVERSION_OK && decoded == code && count == encoded.count);
        free(encoded);
    }

    bad := "\xc0\x80";
    code, count, status := U.character_utf8_to_utf32(bad.data, bad.count, true);

    assert(status == .SOURCE_ILLEGAL && code == 0xfffd && count == 1);
    bad = "\xe2x\x80";
    code, count, status = U.character_utf8_to_utf32(bad.data, bad.count, true);
    assert(status == .SOURCE_ILLEGAL && count == 1);
    block: [16] u8 = .[0xe8, 3, 0, 0, 0x18, 0xfc, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    dest: [36] u8;
    written := A.IMA_ADPCM_decode(A.Adpcm_Info.{ 2, 16, 9 }, block, dest);

    assert(written == 36);

    for frame: 0..8 {
        assert(dest[frame * 4] == 0xe8 && dest[frame * 4 + 1] == 3);
        assert(dest[frame * 4 + 2] == 0x18 && dest[frame * 4 + 3] == 0xfc);
    }

    bits := B.make_bit_array(65);

    defer B.deinit(*bits);
    B.set_bit(*bits, 0);
    B.set_bit(*bits, 64);
    count_set: int;

    for: only_set bits {
        assert(it && (it_index == 0 || it_index == 64));
        count_set += 1;
    }

    assert(count_set == 2);
    bits[64] = false;
    assert(bits[0] && !bits[64]);
    print("ok\n");
}

// Cites: [@gufnz/jaimodules-jai_parser, lexer.jai:2196], [@drshapeless/json-parser, lexer.jai:240]
//= stdout
//| ok
