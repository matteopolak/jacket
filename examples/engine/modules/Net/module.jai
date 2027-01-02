// Net: multiplayer for the engine. An authoritative server simulates the world and replicates entities to clients,
// which predict their own player, interpolate everyone else and agree with the server again after every correction.
//
// ```jai,no_run
// // Mark components that must reach clients. Entities with a `Networked` component are replicated.
// Health :: struct @Replicated {
//     hp: float = 100;
//     stun: float; @Quantize(0.01) // member notes shrink the wire format
// }
//
// // The same movement code runs on the server and, as prediction, on the owning client.
// move_player :: (game: *Game, player: Entity, command: *Input_Command) {
//     transform := get(*game.world, player, Transform);
//     transform.position += Vec3.{ command.move.x, 0, command.move.y } * 5 * game.time.fixed_dt;
// }
//
// spawn_player :: (net: *Net, client: u32) {
//     spawn_with(*net.game.world, Transform.{}, Health.{}, Networked.{ owner = client });
// }
//
// // Server (or run_dedicated_server for a headless one):
// net := net_host(game, .{ port = 7777, on_client_connected = spawn_player });
// net_predict(net, move_player);
//
// // Client:
// net_replicate(Health); // components the client does not use before connecting
// net := net_join(game, "127.0.0.1:7777", .{ name = "ada" });
// net_predict(net, move_player);
// ```
//
// The pieces, each in its own file:
// - wire, codec, codec_io: protobuf wire format driven by type info (field number = member index + 1), delta
//   encoding against a baseline, quantization (`@Quantize`) and smallest-three quaternions (`@SmallestThree`).
// - envelope, schema: the protocol messages as protobuf (`Extensions/Protobuf/Schema` generates their types) and the
//   schema text of the game's replicated components, generated from type info at compile time and run time.
// - transport, transport_udp, transport_websocket, transport_factory: one `Transport` interface over in-process
//   loopback (deterministic loss, latency, jitter, duplication, reordering for tests), UDP and WebSocket.
// - channel: sequence numbers, acks, RTT and jitter, resends, an ordered reliable channel, fragmentation.
// - server, client, interest: handshake, reconnect tokens, snapshots with delta compression against the last
//   acknowledged one, prediction and reconciliation, interpolation, relevancy (uniform grid, priorities, budgets).
// - rpc: typed remote calls. lobby, lobby_http, dedicated: finding games and running headless servers.
//
// Asset handles in components and RPCs travel as the asset's name, so give assets the same names on both ends. An
// asset without a name arrives as an empty handle.
//
// Components must be known (used once, or listed in `net_replicate`) on both ends before connecting: the handshake
// compares a hash of the replicated schema and rejects a mismatch. Counters `NET_BYTES_SENT`, `NET_BYTES_RECEIVED` and
// `NET_ENTITIES_REPLICATED` feed the profiler; `net_stats` and `net_report` feed the editor's network panel.

#import "Basic";
#import "Extensions/Linear";
#import "String";
#import "Sort";
#import "Extensions/Uuid";
#import,dir "../Engine_Math";
#import,dir "../Engine";

#load "wire.jai";
#load "codec.jai";
#load "codec_io.jai";
#load "transport.jai";
#load "transport_udp.jai";
#if OS == .WASM #load "transport_websocket_wasm.jai";
else #load "transport_websocket.jai";
#load "transport_factory.jai";
#load "channel.jai";
#load "envelope.jai";
#load "types.jai";
#load "schema.jai";
#load "interest.jai";
#load "access.jai";
#load "server.jai";
#load "client.jai";
#load "rpc.jai";
#load "session.jai";
#load "lobby.jai";
#if OS != .WASM #load "lobby_http.jai";
#if OS != .WASM #load "dedicated.jai";

#scope_module

Pack :: #import "Extensions/Pack";
Reflect :: #import "Extensions/Reflect";
