#import "Basic";
M :: #import "MacOS_Bundler";
L :: #import "internal/macos-bundler/property-list";

main :: () {
    #assert !#exists(M.checked_append);
    #assert !#exists(M.xml_text_valid);
    #assert !#exists(M.execute);
    builder: String_Builder;

    defer free_buffers(*builder);
    L.open_document(*builder);
    assert(L.write_entry(*builder, "a<&\"'", "value<&\"'\r\né"));
    assert(L.write_entry(*builder, "true", true));
    L.write_key(*builder, "false");
    L.write_bool_value(*builder, false);
    assert(L.write_entry(*builder, "negative", cast(s64) -9223372036854775807 - 1));
    assert(L.write_entry(*builder, "unsigned", cast(u64) 18446744073709551615));

    #if #exists(print_float) {
        assert(L.write_entry(*builder, "real", cast(float64) 0.125));
        assert(L.write_entry(*builder, "large-real", cast(float64) 1.25e100));
        bits: u64 = 0x7ff0000000000000;
        nonfinite: float64;

        memcpy(*nonfinite, *bits, 8);
        assert(!L.write_entry(*builder, "infinity", nonfinite));
        bits = 0x7ff8000000000000;
        memcpy(*nonfinite, *bits, 8);
        assert(!L.write_entry(*builder, "nan", nonfinite));
    } else {
        before_real := builder_string_length(*builder);
        assert(!L.write_entry(*builder, "real", cast(float64) 0.125));
        assert(before_real == builder_string_length(*builder));
    }

    before := builder_string_length(*builder);
    invalid: [1] u8 = .[0xff];

    assert(!L.write_entry(*builder, "bad", cast(string) .{ 1, invalid.data }));
    invalid[0] = 1;
    assert(!L.write_entry(*builder, "bad", cast(string) .{ 1, invalid.data }));

    record: struct {
        value: s64;
    };

    assert(!L.write_entry(*builder, "unsupported", record));
    assert(builder_string_length(*builder) == before);
    L.close_document(*builder);
    value := builder_to_string(*builder);

    defer free(value);
    write_strings(value);
}

// Ours: Jacket's bundle output
//= stdout
//| <?xml version="1.0" encoding="UTF-8"?>
//| <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
//| <plist version="1.0">
//| <dict>
//|   <key>a&lt;&amp;&quot;&apos;</key>
//|   <string>value&lt;&amp;&quot;&apos;&#13;
//| é</string>
//|   <key>true</key>
//|   <true/>
//|   <key>false</key>
//|   <false/>
//|   <key>negative</key>
//|   <integer>-9223372036854775808</integer>
//|   <key>unsigned</key>
//|   <integer>18446744073709551615</integer>
//|   <key>real</key>
//|   <real>0.125</real>
//|   <key>large-real</key>
//|   <real>1.25e+100</real>
//| </dict>
//| </plist>
//= stderr
