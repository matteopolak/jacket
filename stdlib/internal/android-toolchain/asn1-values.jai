#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Decodes the content bytes of an OBJECT IDENTIFIER into its arcs.
//
// The first two arcs share the first base-128 group. A result with no arcs, after a logged error and a failed
// assertion, means the input was empty, ended inside an arc, held an arc over 64 bits, or had more than
// MAX_ARCS arcs.
der_decode_oid :: (data: string) -> Asn_Oid {
    oid: Asn_Oid;

    if data.count < 1 {
        der_fail("empty ASN.1 object identifier");
        return oid;
    }

    // The arc being read is the 128-bit number high:low, shifted left seven bits per input byte.
    high: u64;
    low: u64;
    arc_done := false;

    for byte: data {
        if high > (0xffffffffffffffff >> 7) {
            der_fail("ASN.1 object identifier arc overflow");
            return .{};
        }

        high = (high << 7) | (low >> 57);
        low = (low << 7) | (byte & 127);
        arc_done = (byte & 128) == 0;
        if !arc_done continue;

        if oid.parts_count == 0 {
            if high == 0 && low < 80 {
                oid.parts[0] = low / 40;
                oid.parts[1] = low % 40;
            } else {
                if high > 1 || (high == 1 && low >= 80) {
                    der_fail("ASN.1 object identifier second arc overflow");
                    return .{};
                }

                // The first arc is 2 and the second is the group value minus 80, which can need the carry word.
                oid.parts[0] = 2;
                if high == 1 oid.parts[1] = 0xffffffffffffffff - (79 - low);
                else oid.parts[1] = low - 80;
            }

            oid.parts_count = 2;
        } else {
            if high != 0 || oid.parts_count >= Asn_Oid.MAX_ARCS {
                der_fail("ASN.1 object identifier arc exceeds public representation");
                return .{};
            }

            oid.parts[oid.parts_count] = low;
            oid.parts_count += 1;
        }

        high = 0;
        low = 0;
    }

    if !arc_done {
        der_fail("truncated ASN.1 object identifier arc");
        return .{};
    }

    return oid;
}
