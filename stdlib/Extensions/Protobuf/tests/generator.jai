// test: args("$DIR/fixtures/ping.proto")
#load "../tools/gen.jai";

//= stdout
//| // Generated from protobuf by Extensions/Protobuf/Schema.
//| #scope_module
//| proto_b :: #import "Basic";
//| proto_r :: #import "Extensions/Protobuf";
//| proto_v :: #import "Extensions/Variant";
//| proto_m :: #import "Extensions/Hash_Map";
//| #scope_export
//| Ping :: struct {
//| id: u64;
//| proto_extra: *proto_r.Message_Extra; @json(skip)
//| proto_size :: (v: *Ping, c: *[..] u32) -> s64 {
//| slot := c.count;
//| proto_b.array_add(c, 0);
//| n: s64;
//| n += proto_r.size_field(v.id, .UINT64, 8, c);
//| n = proto_b.min(n + proto_r.unknown_fields(v).count, 2147483648);
//| c.data[slot] = cast(u32) n;
//| return n;
//| }
//| proto_encode :: (v: *Ping, w: *proto_r.Writer) {
//| proto_r.encode_field(w, v.id, .UINT64, 8);
//| proto_r.write_bytes(w, proto_r.unknown_fields(v));
//| }
//| proto_free :: proto_r.free_message;
//| proto_release :: (v: *Ping) {
//| proto_r.release_extra(v);
//| v.* = .{};
//| }
//| proto_equal :: (a: *Ping, b: *Ping) -> bool {
//| return true
//| && proto_r.equal_field(a.id, b.id, .UINT64)
//| && proto_r.bytes_equal(proto_r.unknown_fields(a), proto_r.unknown_fields(b));
//| }
//| proto_merge :: (v: *Ping, r: *proto_r.Reader) -> bool {
//| old_extra := r.extra;
//| r.extra = *v.proto_extra;
//| defer r.extra = old_extra;
//| while proto_r.remaining(r) > 0 {
//| r.tag_start = r.pos;
//| tag := proto_r.read_tag(r);
//| if r.error.kind != .NONE return false;
//| if tag & 7 == 4 return proto_r.end_group(r, tag);
//| if tag == {
//| case 8;
//| if !proto_r.read_field(r, *v.id, .UINT64, tag & 7, "id") return false;
//| continue;
//| }
//| if !proto_r.skip_unknown(r, tag) return false;
//| }
//| return true;
//| }
//| proto_has_required :: false;
//| }
//| proto_registry :: proto_r.Json_Type.[
//| .{"Ping", proto_r.Json_Any(Ping).run},
//| ];
//| proto_text_registry :: proto_r.Text_Type.[
//| .{"Ping", proto_r.Text_Any(Ping).run},
//| ];
