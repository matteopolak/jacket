// Schemas from token soup and from raw text, generated without touching the filesystem: the
// generic call is denied because a generated `dir` or `import_paths` walks arbitrary folders.

SCHEMA_TOKENS :: string.[
    "syntax", "edition", "=", "\"proto2\"", "\"proto3\"", "\"2023\"", ";", "package", "a.b",
    "import", "\"other.proto\"", "public", "weak", "option", "message", "M", "N", "Inner", "{",
    "}", "enum", "E", "A", "B", "oneof", "o", "map", "<", ">", ",", "repeated", "optional",
    "required", "group", "Group", "int32", "int64", "sint32", "fixed64", "double", "bool",
    "string", "bytes", "x", "y", "0", "1", "2", "3", "19000", "536870911", "-1", "[", "]",
    "default", "packed", "true", "false", "features.enum_type", "CLOSED", "OPEN",
    "features.field_presence", "EXPLICIT", "IMPLICIT", "LEGACY_REQUIRED", "reserved", "to",
    "max", "extend", "extensions", "service", "S", "rpc", "Call", "(", ")", "returns",
    "stream", "json_name", "\"n\"", ".", "//", "/*", "*/", "\n",
];

// Text made of schema tokens, so the parser gets past the first token far more often than
// with raw bytes.
schema_soup :: (r: *Rng) -> string {
    builder: String_Builder;
    count := below(r, 120);

    for 1..count {
        append(*builder, SCHEMA_TOKENS[below(r, SCHEMA_TOKENS.count)]);
        append(*builder, ifx chance(r, 8) then "\n" else " ");
    }

    return builder_to_string(*builder);
}

// The generator returns source or an error, never both, and an error points into the text.
fuzz_protobuf_schema_generate :: (r: *Rng) {
    text := ifx chance(r, 4) then gen(r, string) else schema_soup(r);
    options: Target.Generate_Options;
    options.map = cast(Target.Map_Mode) below(r, 3); // CUSTOM needs a map module to name
    options.strip_enum_prefix = chance(r, 2);
    options.grpc = chance(r, 2);

    source, error := Target.protobuf_generate(text, options);

    defer free(source);
    defer free(error.message);

    if error.message.count {
        assert(source.count == 0, "an error comes without source");
        assert(error.line >= 1 && error.column >= 1, "an error has a position");
    } else {
        assert(source.count > 0, "a schema without an error generates source");
    }
}
