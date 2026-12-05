#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// An object identifier held as up to MAX_ARCS numeric arcs. `parts_count` of the `parts` are in use.
Asn_Oid :: struct {
    MAX_ARCS :: 12;
    parts: [MAX_ARCS] u64;
    parts_count := 0;
}

// The first four bytes of every Java keystore file.
KEYSTORE_MAGIC_WORD: u32 : 0xfeedfeed;

// The key-protection algorithm a Java keystore names in its encrypted key info (1.3.6.1.4.1.42.2.17.1.1).
OID_KEY_PROTECTOR :: Asn_Oid.{ parts_count = 11, parts = .[1, 3, 6, 1, 4, 1, 42, 2, 17, 1, 1, 0] };
