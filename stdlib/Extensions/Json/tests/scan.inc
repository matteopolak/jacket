// Decoding for the tests that run every check twice, once per scan path: `test_scan` picks the
// path and `scanned` is `from_json` with it.

test_scan := Json_Scan.AUTO;

scanned :: ($T: Type, text: string, options := Json_Options.{}) -> T, Json_Error {
    with_scan := options;
    with_scan.scan = test_scan;

    return from_json(T, text, with_scan);
}

scanned :: ($T: Type, source: Json_Source, options := Json_Options.{}) -> T, Json_Error {
    with_scan := options;
    with_scan.scan = test_scan;

    return from_json(T, source, with_scan);
}

scanned :: ($T: Type, value: *Json_Value, options := Json_Options.{}) -> T, Json_Error {
    with_scan := options;
    with_scan.scan = test_scan;

    return from_json(T, value, with_scan);
}
