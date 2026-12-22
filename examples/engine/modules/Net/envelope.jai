// The messages Net itself sends, as a protobuf schema. Handshake, input and RPC messages use the
// types generated from it. Snapshots and spawns are written straight into a buffer in this same
// wire format (component payloads are already encoded by the type-driven codec), so the generated
// `Snapshot` type reads them too.

PROTOCOL_VERSION :: 2;

ENVELOPE_SCHEMA :: #string END
syntax = "proto3";

message Component_Desc {
  string name = 1;
  fixed64 hash = 2;
}

// `attempt` tells one join from the next: it is the same in every repeat of a CONNECT and larger in
// each later attempt of that client, whether or not its program started again in between.
message Hello {
  uint32 protocol = 1;
  fixed64 schema_hash = 2;
  string name = 3;
  bytes token = 4;
  repeated Component_Desc components = 5;
  fixed64 attempt = 6;
}

message Welcome {
  uint32 client_id = 1;
  bytes token = 2;
  string session_id = 3;
  uint32 tick_rate = 4;
  uint32 snapshot_hz = 5;
  uint32 server_tick = 6;
  bool resumed = 7;
  double server_time = 8;
  repeated Component_Desc components = 9;
  fixed64 attempt = 10; // the one this answers
}

message Reject {
  string reason = 1;
}

message Input_Cmd {
  uint32 tick = 1;
  uint32 actions = 2;
  float move_x = 3;
  float move_y = 4;
  float look_yaw = 5;
  float look_pitch = 6;
  repeated float axes = 7;
}

message Input_Batch {
  repeated Input_Cmd commands = 1;
  uint32 ack_snapshot = 2;
  fixed32 ack_bits = 3;
}

message Component_Update {
  uint32 component = 1;
  bytes data = 2;
}

message Entity_Update {
  uint32 net_id = 1;
  uint32 baseline_tick = 2;
  repeated Component_Update components = 3;
  repeated uint32 removed = 4;
}

message Snapshot {
  uint32 tick = 1;
  uint32 input_tick = 2;
  double time = 3;
  repeated Entity_Update entities = 4;
  uint32 sequence = 5;
}

message Spawn {
  uint32 net_id = 1;
  uint32 owner = 2;
  uint32 tick = 3;
  repeated Component_Update components = 4;
}

message Despawn {
  uint32 net_id = 1;
}

message Rpc {
  uint32 id = 1;
  uint32 sender = 2;
  uint32 target = 3;
  bytes payload = 4;
}
END;

Env :: #import "Extensions/Protobuf/Schema"(TEXT = ENVELOPE_SCHEMA);
Proto :: #import "Extensions/Protobuf";

// The first byte of every message Net sends through the connection.
Message_Kind :: enum u8 {
    SNAPSHOT :: 10;
    INPUT :: 11;
    SPAWN :: 20;
    DESPAWN :: 21;
    RPC :: 22;
    PING :: 30;
}
