// Binary, JSON and text format conformance protocol. Supply PROTOBUF_ROOT with jaic -add at build time.
#import "Basic";
Proto :: #import "Extensions/Protobuf";
Protocol :: #import "Extensions/Protobuf/Schema"(PATH = #run tprint("%/conformance/conformance.proto", PROTOBUF_ROOT));
P2 :: #import "Extensions/Protobuf/Schema"(PATH = #run tprint("%/src/google/protobuf/test_messages_proto2.proto", PROTOBUF_ROOT));
P3 :: #import "Extensions/Protobuf/Schema"(PATH = #run tprint("%/src/google/protobuf/test_messages_proto3.proto", PROTOBUF_ROOT));
E2 :: #import "Extensions/Protobuf/Schema"(PATH = #run tprint("%/editions/golden/test_messages_proto2_editions.proto", PROTOBUF_ROOT));
E3 :: #import "Extensions/Protobuf/Schema"(PATH = #run tprint("%/editions/golden/test_messages_proto3_editions.proto", PROTOBUF_ROOT));
E23 :: #import "Extensions/Protobuf/Schema"(PATH = #run tprint("%/conformance/test_protos/test_messages_edition2023.proto", PROTOBUF_ROOT));

C :: Protocol.conformance;

libc :: #system_library "c";
read_fd :: (fd: s32, data: *u8, count: u64) -> s64 #foreign libc "read";
write_fd :: (fd: s32, data: *u8, count: u64) -> s64 #foreign libc "write"; @WritesOutput(0)

read_exact :: (bytes: [] u8) -> bool {
    pos: s64;
    while pos < bytes.count {
        n := read_fd(0, bytes.data + pos, cast(u64) (bytes.count - pos));
        if n <= 0 return false;
        pos += n;
    }

    return true;
}

write_exact :: (bytes: [] u8) -> bool {
    pos: s64;
    while pos < bytes.count {
        n := write_fd(1, bytes.data + pos, cast(u64) (bytes.count - pos));
        if n <= 0 return false;
        pos += n;
    }

    return true;
}

transcode :: ($T: Type, request: C.ConformanceRequest, registry: [] Proto.Json_Type, text_registry: [] Proto.Text_Type) -> C.ConformanceResponse {
    response: C.ConformanceResponse;
    options := Proto.Json_Options.{ registry = registry };
    text_options := Proto.Text_Options.{ registry = text_registry, print_unknown_fields = request.print_unknown_fields };

    if request.test_category == .JSON_IGNORE_UNKNOWN_PARSING_TEST options.ignore_unknown_fields = true;

    value: T;
    error: Proto.Protobuf_Error;

    if request.payload.which == .PROTOBUF_PAYLOAD value, error = Proto.decode(T, request.payload.protobuf_payload);
    else if request.payload.which == .TEXT_PAYLOAD value, error = Proto.from_text(T, request.payload.text_payload, text_options);
    else value, error = Proto.from_json(T, request.payload.json_payload, options);

    defer Proto.free_protobuf(*value);

    if error.kind != .NONE {
        response.result.which = .PARSE_ERROR;
        response.result.parse_error = sprint("protobuf error % at %: % %", error.kind, error.offset, error.path, error.message);
        return response;
    }

    if request.requested_output_format == .TEXT_FORMAT {
        response.result.which = .TEXT_PAYLOAD;
        response.result.text_payload = Proto.to_text(value, text_options);

        return response;
    }

    if request.requested_output_format == .JSON {
        text, je := Proto.to_json(value, options);

        if je.kind != .NONE {
            response.result.which = .SERIALIZE_ERROR;
            response.result.serialize_error = sprint("json encode error %: % %", je.kind, je.path, je.message);
        } else {
            response.result.which = .JSON_PAYLOAD;
            response.result.json_payload = text;
        }

        return response;
    }

    encoded, ee := Proto.encode(value);

    if ee.kind != .NONE {
        response.result.which = .SERIALIZE_ERROR;
        response.result.serialize_error = sprint("protobuf encode error %: %", ee.kind, ee.path);
    } else {
        response.result.which = .PROTOBUF_PAYLOAD;
        response.result.protobuf_payload = encoded;
    }

    return response;
}

// The tests name an Any's type in one schema while the message under test is from another, so
// the text codecs of every test schema are listed together.
text_types: [..] Proto.Text_Type;

collect_text_types :: () {
    for P2.proto_text_registry array_add(*text_types, it);
    for P3.proto_text_registry array_add(*text_types, it);
    for E2.proto_text_registry array_add(*text_types, it);
    for E3.proto_text_registry array_add(*text_types, it);
    for E23.proto_text_registry array_add(*text_types, it);
}

respond :: (request: C.ConformanceRequest) -> C.ConformanceResponse {
    result: C.ConformanceResponse;

    if request.message_type == "conformance.FailureSet" {
        result.result.which = .PROTOBUF_PAYLOAD;
        return result;
    }

    input_ok := request.payload.which == .PROTOBUF_PAYLOAD || request.payload.which == .JSON_PAYLOAD || request.payload.which == .TEXT_PAYLOAD;
    output_ok := request.requested_output_format == .PROTOBUF || request.requested_output_format == .JSON || request.requested_output_format == .TEXT_FORMAT;

    if !input_ok || !output_ok {
        result.result.which = .SKIPPED;
        result.result.skipped = copy_string("the JSPB format is out of scope");
        return result;
    }

    if request.message_type == "protobuf_test_messages.proto2.TestAllTypesProto2" return transcode(P2.protobuf_test_messages.proto2.TestAllTypesProto2, request, P2.proto_registry, text_types);
    if request.message_type == "protobuf_test_messages.proto3.TestAllTypesProto3" return transcode(P3.protobuf_test_messages.proto3.TestAllTypesProto3, request, P3.proto_registry, text_types);
    if request.message_type == "protobuf_test_messages.editions.proto2.TestAllTypesProto2" return transcode(E2.protobuf_test_messages.editions.proto2.TestAllTypesProto2, request, E2.proto_registry, text_types);
    if request.message_type == "protobuf_test_messages.editions.proto3.TestAllTypesProto3" return transcode(E3.protobuf_test_messages.editions.proto3.TestAllTypesProto3, request, E3.proto_registry, text_types);
    if request.message_type == "protobuf_test_messages.editions.TestAllTypesEdition2023" return transcode(E23.protobuf_test_messages.editions.TestAllTypesEdition2023, request, E23.proto_registry, text_types);

    result.result.which = .SKIPPED;
    result.result.skipped = sprint("unsupported message/edition: %", request.message_type);

    return result;
}

main :: () {
    collect_text_types();

    while true {
        header: [4] u8;
        if !read_exact(header) break;

        count: u32;
        for header count |= (cast(u32) it) << cast(u32) (8 * it_index);
        if count > 67108864 break; // Bound framing independently of the protobuf decoder.

        bytes := NewArray(cast(s64) count, u8);

        defer free(bytes.data);
        if !read_exact(bytes) break;

        request, error := Proto.decode(C.ConformanceRequest, bytes);

        defer Proto.free_protobuf(*request);
        response: C.ConformanceResponse;

        if error.kind != .NONE {
            response.result.which = .RUNTIME_ERROR;
            response.result.runtime_error = copy_string("invalid ConformanceRequest");
        } else response = respond(request);

        defer Proto.free_protobuf(*response);
        encoded, ee := Proto.encode(response);

        defer free(encoded.data);
        if ee.kind != .NONE break;
        for *header it.* = cast(u8) ((cast(u64) encoded.count >> cast(u64) (8 * it_index)) & 255);
        if !write_exact(header) || !write_exact(encoded) break;
    }
}
