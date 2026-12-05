#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Decodes the content octets of an ASN.1 OBJECT IDENTIFIER into its arcs.
//
// Splits the first octet group into the first two arcs. Returns an empty identifier when the data is empty or
// truncated, an arc does not fit 64 bits, or there are more than 12 arcs; each case logs an error and fails an
// assertion.
asn1_decode_object_identifier :: (data: string) -> ASN1_Object_Identifier {
    result: ASN1_Object_Identifier;

    if data.count < 1 {
        wire_failure("empty ASN.1 object identifier");
        return result;
    }

    high: u64;
    low: u64;
    complete := false;

    for byte: data {
        if high > (0xffffffffffffffff >> 7) {
            wire_failure("ASN.1 object identifier arc overflow");
            return .{};
        }

        high = (high << 7) | (low >> 57);
        low = (low << 7) | (byte & 127);
        complete = (byte & 128) == 0;
        if !complete continue;

        if result.parts_count == 0 {
            if high == 0 && low < 80 {
                result.parts[0] = low / 40;
                result.parts[1] = low % 40;
            } else {
                if high > 1 || (high == 1 && low >= 80) {
                    wire_failure("ASN.1 object identifier second arc overflow");
                    return .{};
                }

                result.parts[0] = 2;
                // Subtracting80 across the carry word yields a valid u64 arc.
                if high == 1 result.parts[1] = 0xffffffffffffffff - (79 - low);
                else result.parts[1] = low - 80;
            }

            result.parts_count = 2;
        } else {
            if high != 0 || result.parts_count >= ASN1_Object_Identifier.MAX_SUBIDENTIFIERS {
                wire_failure("ASN.1 object identifier arc exceeds public representation");
                return .{};
            }

            result.parts[result.parts_count] = low;
            result.parts_count += 1;
        }

        high = 0;
        low = 0;
    }

    if !complete {
        wire_failure("truncated ASN.1 object identifier arc");
        return .{};
    }

    return result;
}
