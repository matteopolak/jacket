// UDP transport: one non-blocking socket per transport (`Extensions/Udp`). A server learns clients from the
// source address of their first datagram; a client talks to the one address it connected to.

// Makes a UDP transport bound to `bind_address:port` (port 0 picks one; read it from `udp_port`). Returns null when the
// socket cannot be opened (or on WASM, which has no UDP).
udp_transport :: (bind_address := "0.0.0.0", port: u16 = 0) -> *Transport {
    socket, ok := Udp.udp_open(bind_address, port);
    if !ok return null;

    state := New(Udp_State);
    state.socket = socket;
    state.client_only = false;
    array_resize(*state.buffer, 2048, initialize = false);

    t := New(Transport);
    t.name = "udp";
    t.data = state;
    t.max_packet = 1200;
    t.send = udp_send;
    t.poll = udp_poll;
    t.connect = udp_connect;
    t.disconnect = udp_disconnect;
    t.close = udp_close_transport;

    return t;
}

// The local port a UDP transport is bound to (0 for other transports).
udp_port :: (t: *Transport) -> u16 {
    if t.name != "udp" return 0;
    state := cast(*Udp_State) t.data;
    return state.socket.port;
}

#scope_file

Udp :: #import "Extensions/Udp";

Udp_State :: struct {
    socket: Udp.Udp_Socket;
    // Peer n is `peers[n - 1]`; an entry with port 0 is free.
    peers: [..] Udp.Udp_Address;
    client_only: bool;
    buffer: [..] u8;
}

udp_find_peer :: (state: *Udp_State, address: Udp.Udp_Address) -> Peer {
    for state.peers if it.port == address.port && it.ip == address.ip return cast(Peer) (it_index + 1);
    return NO_PEER;
}

udp_add_peer :: (state: *Udp_State, address: Udp.Udp_Address) -> Peer {
    for *state.peers if it.port == 0 {
        it.* = address;
        return cast(Peer) (it_index + 1);
    }

    array_add(*state.peers, address);

    return cast(Peer) state.peers.count;
}

udp_connect :: (t: *Transport, address: string) -> Peer {
    state := cast(*Udp_State) t.data;
    parsed, ok := Udp.udp_parse_address(address);

    if !ok || parsed.port == 0 return NO_PEER;

    state.client_only = true;
    existing := udp_find_peer(state, parsed);
    if existing != NO_PEER return existing;

    return udp_add_peer(state, parsed);
}

udp_disconnect :: (t: *Transport, peer: Peer) {
    state := cast(*Udp_State) t.data;
    if peer == NO_PEER || peer > cast(Peer) state.peers.count return;
    state.peers[peer - 1] = .{};
}

udp_send :: (t: *Transport, peer: Peer, bytes: [] u8) {
    state := cast(*Udp_State) t.data;
    if peer == NO_PEER || peer > cast(Peer) state.peers.count return;

    address := state.peers[peer - 1];
    if address.port == 0 return;

    Udp.udp_send(*state.socket, address, bytes);
}

udp_poll :: (t: *Transport, event: *Transport_Event) -> bool {
    state := cast(*Udp_State) t.data;

    while true {
        size, from := Udp.udp_receive(*state.socket, state.buffer);
        if size < 0 return false;

        peer := udp_find_peer(state, from);
        data := bytes_view(state.buffer, 0, size);

        if peer == NO_PEER {
            // A client ignores strangers; a server meets a new client by its first datagram.
            if state.client_only continue;
            peer = udp_add_peer(state, from);
        }

        event.* = .{ kind = .PACKET, peer = peer, data = data };

        return true;
    }

    return false;
}

udp_close_transport :: (t: *Transport) {
    state := cast(*Udp_State) t.data;

    Udp.udp_close(*state.socket);
    array_free(state.peers);
    array_free(state.buffer);
    free(state);
}
