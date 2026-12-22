// The types of the network layer: components a game uses, the configuration, and the state of a
// running server or client.

// Marks an entity as replicated. The server gives it a network id on first sight and sends every
// component whose struct is marked `@Replicated` to the clients that can see it. `owner` is the
// client that controls it (0: the server). Entities owned by a client are driven by that client's
// input through the `predict` hook. The id belongs to one entity of one running server: a copy of the
// entity gets an id of its own, and scenes do not save it.
//
// ```jai
// player := spawn_with(*game.world, Transform.{}, Health.{}, Networked.{ owner = client_id });
// ```
Networked :: struct {
    id: u32; @transient // assigned by the server
    owner: u32;
}

// Entities with this tag are sent to every client, wherever they are.
Always_Relevant :: struct {}

// One tick of a player's input. `actions` is a bitmask the game defines (bit 0 jump...), `move`
// and `look` are analog (look is yaw and pitch), `axes` carry anything else (triggers, sticks).
// `tick` counts the client's fixed steps and is how the server and client agree on which command
// a state belongs to.
Input_Command :: struct {
    tick: u32;
    actions: u32;
    move: Vec2;
    look: Vec2;
    axes: [2] float;
}

// Whether a bit of `actions` is set.
action_down :: inline (command: *Input_Command, bit: u32) -> bool {
    return (command.actions & (cast(u32) 1 << bit)) != 0;
}

// Runs one input command on an entity. The same procedure runs on the server (the authority) and
// on the client (prediction), so write it as a pure function of the entity's replicated
// components, the command and `game.time.fixed_dt`.
Predict_Proc :: #type (game: *Game, entity: Entity, command: *Input_Command);

// Fills in the input for the client's next fixed step.
Input_Proc :: #type (game: *Game, command: *Input_Command);

// Which transport to make when none is given.
Transport_Kind :: enum u8 {
    UDP;
    WEBSOCKET;
}

// Whether this end is the server or a client.
Net_Role :: enum u8 {
    SERVER;
    CLIENT;
}

// Where a client is in joining a server.
Net_State :: enum u8 {
    DISCONNECTED;
    CONNECTING;
    CONNECTED;
    REJECTED;
}

// Everything configurable, with defaults that work for a small action game. `.{}` is fine.
Net_Config :: struct {
    // A ready-made transport (Net takes ownership); null makes one of `kind` from the address.
    transport: *Transport;
    kind: Transport_Kind;
    port: u16 = 7777;
    bind_address := "0.0.0.0";

    name := "player"; // shown in lobbies and logs
    session_name := "Jacket game";
    map := "default";
    max_clients: s32 = 16;

    // Rates. A snapshot goes out every `fixed_hz / snapshot_hz` fixed steps.
    snapshot_hz: s32 = 20;
    input_redundancy: s32 = 5; // commands per packet, newest first
    input_buffer: s32 = 2; // commands the server keeps in hand to ride out jitter

    // Time, in seconds.
    timeout := 5.0; // no packet for this long: the connection is dead
    reconnect_grace := 10.0; // a dead client's entities stay this long for a reconnect
    connect_retry := 0.2;
    keepalive := 0.25;

    // Interest management.
    relevance_radius := 64.0; // entities farther than this from the player are not sent at all
    near_radius := 16.0; // inside this an entity updates every snapshot
    min_update_rate := 0.1; // fraction of snapshots an entity at the edge of relevance gets
    cell_size := 16.0; // grid cell of the spatial index
    bandwidth_budget: s32 = 1100; // bytes of snapshot per client per snapshot (0: unlimited)

    // Snapshot interpolation.
    interpolation_delay := 0.0; // seconds behind the server; 0 picks it from the measured jitter
    max_extrapolation := 0.25;

    // Prediction.
    reconcile_tolerance := 0.005; // how far a predicted state may be from the server's before it is corrected
    smoothing := true; // blend visible corrections instead of snapping
    smoothing_half_life := 0.08;
    snap_distance := 2.0; // corrections beyond this snap at once

    // Component precision. Transform positions are sent in millimetres and rotations in 32 bits.
    replicate_transform := true;

    // Makes ids and tokens repeatable (tests); 0 uses the system's random source.
    seed: u64;
    mtu: s32 = 1200;

    // Where the client sends reconnect attempts: the token from a previous session.
    token: [16] u8;
    has_token: bool;

    // Callbacks. Client ids start at 1.
    on_client_connected: (net: *Net, client: u32);
    on_client_disconnected: (net: *Net, client: u32);
    on_connected: (net: *Net);
    on_disconnected: (net: *Net, reason: string);
}

// Which components are sent and how, agreed in the handshake by name and schema hash.
Schema_Component :: struct {
    id: s32; // the component's registry id
    name: string;
    initializer: (*void) #no_context;
    codec: *Struct_Codec;
    hash: u64;
    offset: s64; // in an `Entity_State`'s data
    size: s64;
}

// The replicated components, sorted by name. The index is the id on the wire (plus one).
Net_Schema :: struct {
    components: [..] Schema_Component;
    hash: u64;
    state_size: s64;
}

// The replicated components of one entity at one server tick, packed side by side.
Entity_State :: struct {
    tick: u32; // 0: empty
    mask: u64; // bit per schema index
    data: [..] u8;
}

// A command waiting on the server.
Command_Queue :: struct {
    list: [..] Input_Command; // sorted by tick
    last_processed: u32;
    last_command: Input_Command;
    started: bool;
    starved: s64;
}

// What the server remembers per client and entity.
Known_Entity :: struct {
    net_id: u32; // 0: not known to this client
    baseline: Entity_State; // the newest state the client has acknowledged
    accumulator: float;
    epoch: s64;
    spawn_tick: u32;
    last_diff_sequence: u32; // newest snapshot that carried a change for this entity
    spawn_message: u16; // the reliable message that created it on the client
    confirmed: bool; // that message is known to have arrived
    confirmed_after: u32; // snapshots sent after this sequence were seen by a client that has the entity
    acked_sequence: u32;
}

// The state the server sent in one snapshot, until the client says it arrived.
Pending_Entry :: struct {
    slot: u32;
    net_id: u32;
    mask: u64;
    offset: s64; // into Pending_Snapshot.bytes
}

Pending_Snapshot :: struct {
    sequence: u32; // 0: unused
    tick: u32;
    entries: [..] Pending_Entry;
    bytes: [..] u8;
}

SNAPSHOT_HISTORY :: 64;

// How a client slot on the server is doing.
Client_Status :: enum u8 {
    CONNECTED;
    LOST; // no packets: the entities wait for a reconnect
}

// One connected client, as the server sees it.
Net_Client :: struct {
    id: u32;
    peer: Peer;
    status: Client_Status;
    name: string;
    token: Uuid;
    attempt: u64; // the attempt to join that its streams belong to (`Hello.attempt`)
    session: Uuid;
    conn: Conn;
    last_seen: float64;
    lost_at: float64;

    commands: Command_Queue;
    known: [..] Known_Entity; // by entity slot
    pending: [SNAPSHOT_HISTORY] Pending_Snapshot;
    snapshot_sequence: u32;
    last_snapshot_tick: u32;
    unconfirmed: [..] Unconfirmed_Spawn;
    center: Vec3;
    has_center: bool;
    resumed_flag: bool;
    new_client: bool;
}

// A spawn message sent to a client and not yet acknowledged.
Unconfirmed_Spawn :: struct {
    slot: u32;
    net_id: u32;
    message: u16;
}

// A replicated entity on the server.
Server_Entity :: struct {
    id: u32; // 0: slot free
    entity: Entity;
    generation: u32;
    owner: u32;
    position: Vec3;
    has_position: bool;
    always: bool; // sent to everyone: tagged `Always_Relevant`, or has no position
}

// A replicated entity on a client.
Client_Entity :: struct {
    id: u32; // 0: unused
    entity: Entity;
    owner: u32;
    last_tick: u32;
    updates: s64; // snapshots that changed this entity
    history: [16] Entity_State;
    history_next: s32;
    samples: [8] Interp_Sample;
    sample_count: s32;
    sample_next: s32;
}

// A transform the server sent, for interpolation.
Interp_Sample :: struct {
    time: float64;
    transform: Transform;
}

// A state the client predicted after running one command.
Predicted_State :: struct {
    tick: u32; // the command's tick; 0: unused
    data: [..] u8;
}

// A registered RPC.
Rpc_Handler :: #type (game: *Game, sender: u32, message: *void);

Rpc_Entry :: struct {
    name: string;
    id: u32;
    type: Type;
    codec: *Struct_Codec;
    handler: Rpc_Handler;
}

// Sends to the server.
RPC_SERVER :: 0;

// Sends to every client.
RPC_ALL: u32 : 0xFFFF_FFFF;

// A running server or client. Make one with `net_host` or `net_join`.
Net :: struct {
    game: *Game;
    role: Net_Role;
    state: Net_State;
    config: Net_Config;
    transport: *Transport;
    owns_transport: bool;
    address: string;
    has_token: bool;
    schema: Net_Schema;
    transform_index: s32 = -1;
    schema_registry_count: s64;
    now: float64;
    rng: Prng;
    session: Uuid;

    // Hooks.
    predict: Predict_Proc;
    sample_input: Input_Proc;
    rpcs: [..] Rpc_Entry;

    // Server side.
    clients: [..] *Net_Client;
    next_client_id: u32 = 1;
    entities: [..] Server_Entity; // by slot
    free_slots: [..] u32;
    epoch: s64;
    snapshot_interval: s32;
    last_snapshot_tick: s64 = -1;
    grid: Interest_Grid;
    always_relevant: [..] u32;

    // Client side.
    client_id: u32;
    server_peer: Peer;
    conn: Conn;
    token: Uuid;
    resumed: bool;
    reject_reason: string;
    last_connect_attempt: float64;
    connect_started: float64;
    attempt: u64; // which attempt to join this is (`Hello.attempt`)
    server_tick_rate: s32;
    server_dt: float;
    remote: [..] Client_Entity; // by slot
    local_commands: [..] Input_Command; // unacknowledged
    command_tick: u32;
    acked_command: u32;
    predicted: [..] Entity_State; // ring by command tick
    predicted_entity: Entity;
    predicted_id: u32;
    snapshot_acks: u32; // newest snapshot sequence received
    snapshot_ack_bits: u32;
    snapshot_seen: bool;
    time_offset: float64; // server time minus local time
    time_synced: bool;
    last_server_time: float64;
    last_server_tick: u32;
    smoothing_offset: Vec3;
    applied_offset: Vec3;
    interp_delay: float;
    corrections: s64;
    server_time_jitter: float;
    last_sent_command: u32;
    last_acks_sent: u32;
    owned_state: Entity_State;

    // Scratch buffers reused every frame.
    writer: Byte_Writer;
    entity_writer: Byte_Writer;

    stats: Net_Stats; // the client's connection, or the server's totals
}
