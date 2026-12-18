// One interface for moving datagrams between machines. The reliability layer, handshake and
// replication sit on top and do not know which transport carries their packets: in-process
// loopback (tests), UDP, or WebSocket (the fallback and the browser build).

// An opaque handle for the other end of a connection, chosen by the transport.
Peer :: u32;

// Zero is "no peer".
NO_PEER :: 0;

// What `poll` reports.
Transport_Event_Kind :: enum u8 {
    PACKET; // a datagram arrived from `peer`
    CONNECTED; // a new peer was seen (a server learning of a client)
    DISCONNECTED; // the transport knows the peer is gone
}

// One thing that happened on a transport. `data` is only valid until the next `poll`.
Transport_Event :: struct {
    kind: Transport_Event_Kind;
    peer: Peer;
    data: [] u8;
}

// A way to move datagrams. Create one with `loopback_transport`, `udp_transport` or
// `websocket_transport` and hand it to `Net_Config.transport`, or let `net_host`/`net_join` make
// one from the address.
Transport :: struct {
    name: string;
    data: *void;

    // Largest datagram `send` accepts.
    max_packet: s32 = 1200;

    // The transport itself delivers in order and without loss (a WebSocket). Packets still carry
    // sequence numbers, so everything above works the same.
    reliable: bool;

    // Sends one datagram to `peer`. May silently drop (it is a datagram).
    send: (t: *Transport, peer: Peer, bytes: [] u8);

    // Reports the next event, if any.
    poll: (t: *Transport, event: *Transport_Event) -> bool;

    // Client side: starts talking to the server at `address`. Returns its peer, or `NO_PEER`.
    connect: (t: *Transport, address: string) -> Peer;

    // Forgets a peer (and closes its connection if the transport has one).
    disconnect: (t: *Transport, peer: Peer);

    // Releases the transport.
    close: (t: *Transport);
}

// Sends through the transport.
send :: inline (t: *Transport, peer: Peer, bytes: [] u8) {
    t.send(t, peer, bytes);
}

// Reports the next event; false when there is none.
poll :: inline (t: *Transport, event: *Transport_Event) -> bool {
    return t.poll(t, event);
}

// Releases the transport and what it owns.
close :: (t: *Transport) {
    if t.close t.close(t);
}

// In-process loopback

// How a link treats packets. Applied to packets sent *from* an endpoint, so the two directions
// can differ.
Link_Conditions :: struct {
    latency: float; // seconds
    jitter: float; // up to this much extra, seconds
    loss: float; // 0..1 chance a packet is dropped
    duplicate: float; // 0..1 chance a packet is delivered twice
    reorder: float; // 0..1 chance a packet is held back an extra `reorder_delay`
    reorder_delay: float = 0.04;
    bandwidth: s64; // bytes per second; 0 for unlimited (excess packets are dropped)
}

// Counts of what the loopback did, for tests.
Loopback_Stats :: struct {
    sent: s64;
    delivered: s64;
    dropped: s64;
    duplicated: s64;
    reordered: s64;
    bytes: s64;
}

Loopback_Packet :: struct {
    deliver_at: float64;
    order: s64;
    from: u32;
    to: u32;
    data: [..] u8;
}

Loopback_Endpoint :: struct {
    id: u32;
    name: string;
    alive: bool;
    conditions: Link_Conditions;
    known_peers: [..] u32; // peers this endpoint has been told about (CONNECTED reported)
    inbox: [..] Loopback_Packet; // delivered, waiting for `poll`
    scratch: [..] u8; // the bytes of the packet being reported
    window_start: float64; // bandwidth accounting
    window_bytes: s64;
    network: *Loopback_Network;
}

// A simulated network, shared by every loopback transport made from it. Time on it is virtual:
// nothing moves until `loopback_advance`, so a test is exactly repeatable. Loss, jitter,
// duplication and reordering come from a seeded generator.
Loopback_Network :: struct {
    now: float64;
    rng: Prng;
    endpoints: [..] *Loopback_Endpoint;
    in_flight: [..] Loopback_Packet; // sorted by deliver_at, then order
    next_order: s64;
    default_conditions: Link_Conditions; // given to new endpoints
    stats: Loopback_Stats;
}

// A network with this seed. Free it with `free_loopback`.
loopback_network :: (seed: u64 = 1) -> *Loopback_Network {
    network := New(Loopback_Network);
    network.rng.state = ifx seed then seed else 1;
    return network;
}

// Releases the network and its endpoints. Close or leave transports first.
free_loopback :: (network: *Loopback_Network) {
    for network.endpoints free_endpoint(it);
    for *network.in_flight array_free(it.data);

    array_free(network.endpoints);
    array_free(network.in_flight);
    free(network);
}

// Lets `dt` seconds pass: packets whose delivery time has come become readable.
loopback_advance :: (network: *Loopback_Network, dt: float64) {
    network.now += dt;

    taken := 0;

    for *packet: network.in_flight {
        if packet.deliver_at > network.now break;

        taken += 1;

        endpoint := find_endpoint(network, packet.to);

        if endpoint && endpoint.alive {
            array_add(*endpoint.inbox, packet.*);
            network.stats.delivered += 1;
        } else {
            array_free(packet.data);
            network.stats.dropped += 1;
        }
    }

    if taken remove_front(*network.in_flight, taken);
}

// A transport that listens under `name` on the network.
loopback_listen :: (network: *Loopback_Network, name: string) -> Transport {
    return make_endpoint(network, name);
}

// A transport for a client. Its `connect` takes the listener's name.
loopback_client :: (network: *Loopback_Network, name := "client") -> Transport {
    return make_endpoint(network, name);
}

// Changes how packets sent from this transport's endpoint are treated.
set_conditions :: (t: *Transport, conditions: Link_Conditions) {
    endpoint := cast(*Loopback_Endpoint) t.data;
    endpoint.conditions = conditions;
}

// Kills the endpoint without telling anyone, like a cable pull: nothing more is sent or received.
loopback_kill :: (t: *Transport) {
    endpoint := cast(*Loopback_Endpoint) t.data;
    endpoint.alive = false;
}

// The network a loopback transport belongs to, for reading its counters.
loopback_of :: (t: *Transport) -> *Loopback_Network {
    endpoint := cast(*Loopback_Endpoint) t.data;
    return endpoint.network;
}

#scope_file

make_endpoint :: (network: *Loopback_Network, name: string) -> Transport {
    endpoint := New(Loopback_Endpoint);
    endpoint.id = cast(u32) network.endpoints.count + 1;
    endpoint.name = copy_string(name);
    endpoint.alive = true;
    endpoint.conditions = network.default_conditions;
    endpoint.network = network;
    array_add(*network.endpoints, endpoint);

    t: Transport;
    t.name = "loopback";
    t.data = endpoint;
    t.send = loopback_send;
    t.poll = loopback_poll;
    t.connect = loopback_connect;
    t.disconnect = (t: *Transport, peer: Peer) {};
    t.close = loopback_close;

    return t;
}

find_endpoint :: (network: *Loopback_Network, id: u32) -> *Loopback_Endpoint {
    if id == 0 || id > cast(u32) network.endpoints.count return null;
    return network.endpoints[id - 1];
}

free_endpoint :: (endpoint: *Loopback_Endpoint) {
    for *endpoint.inbox array_free(it.data);

    array_free(endpoint.inbox);
    array_free(endpoint.known_peers);
    array_free(endpoint.scratch);
    free(endpoint.name.data);
    free(endpoint);
}

loopback_connect :: (t: *Transport, address: string) -> Peer {
    endpoint := cast(*Loopback_Endpoint) t.data;

    for endpoint.network.endpoints {
        if it.name == address && it.alive return it.id;
    }

    return NO_PEER;
}

loopback_close :: (t: *Transport) {
    endpoint := cast(*Loopback_Endpoint) t.data;
    endpoint.alive = false;
}

loopback_send :: (t: *Transport, peer: Peer, bytes: [] u8) {
    endpoint := cast(*Loopback_Endpoint) t.data;
    network := endpoint.network;

    if !endpoint.alive return;

    network.stats.sent += 1;
    network.stats.bytes += bytes.count;
    c := endpoint.conditions;

    if c.bandwidth > 0 {
        if network.now - endpoint.window_start >= 1 {
            endpoint.window_start = network.now;
            endpoint.window_bytes = 0;
        }

        if endpoint.window_bytes + bytes.count > c.bandwidth {
            network.stats.dropped += 1;
            return;
        }

        endpoint.window_bytes += bytes.count;
    }

    if c.loss > 0 && next_float(*network.rng) < c.loss {
        network.stats.dropped += 1;
        return;
    }

    copies := 1;

    if c.duplicate > 0 && next_float(*network.rng) < c.duplicate {
        copies = 2;
        network.stats.duplicated += 1;
    }

    for 1..copies {
        delay := cast(float64) c.latency;
        if c.jitter > 0 delay += cast(float64) (next_float(*network.rng) * c.jitter);

        if c.reorder > 0 && next_float(*network.rng) < c.reorder {
            delay += cast(float64) c.reorder_delay;
            network.stats.reordered += 1;
        }

        packet: Loopback_Packet;
        packet.deliver_at = network.now + delay;
        packet.order = network.next_order;
        network.next_order += 1;
        packet.from = endpoint.id;
        packet.to = peer;
        array_resize(*packet.data, bytes.count, initialize = false);
        memcpy(packet.data.data, bytes.data, bytes.count);

        // Keep the list ordered by delivery time (stable for equal times).
        index := network.in_flight.count;
        while index > 0 && network.in_flight[index - 1].deliver_at > packet.deliver_at index -= 1;

        array_insert_at(*network.in_flight, packet, index);
    }
}

loopback_poll :: (t: *Transport, event: *Transport_Event) -> bool {
    endpoint := cast(*Loopback_Endpoint) t.data;
    if !endpoint.alive return false;

    // A packet from a peer we have not met is reported as a connection first.
    for endpoint.inbox {
        known := false;
        for peer: endpoint.known_peers if peer == it.from known = true;

        if !known {
            array_add(*endpoint.known_peers, it.from);
            event.* = .{ kind = .CONNECTED, peer = it.from };
            return true;
        }

        break;
    }

    if !endpoint.inbox.count return false;

    packet := endpoint.inbox[0];

    array_ordered_remove_by_index(*endpoint.inbox, 0);

    array_resize(*endpoint.scratch, packet.data.count, initialize = false);
    memcpy(endpoint.scratch.data, packet.data.data, packet.data.count);
    array_free(packet.data);

    event.* = .{ kind = .PACKET, peer = packet.from, data = endpoint.scratch };

    return true;
}

// Drops the first `count` elements of an array, keeping the order of the rest.
remove_front :: (array: *[..] $T, count: s64) {
    remaining := array.count - count;
    if remaining > 0 memcpy(array.data, array.data + count, remaining * size_of(T));
    array.count = max(remaining, 0);
}
