#import "Basic";
#import "Extensions/Testing";
#import,dir "../modules/Engine_Math";
#import "Extensions/Linear";
#import,dir "../modules/Engine";
#import,dir "../modules/Net";

// Two ends of a connection over a simulated link, driven in 10 ms steps.
Pair :: struct {
    network: *Loopback_Network;
    a: Transport;
    b: Transport;
    a_peer: Peer; // how `a` addresses `b`
    b_peer: Peer;
    conn_a: Conn;
    conn_b: Conn;
    now: float64;
}

make_pair :: (seed: u64, conditions: Link_Conditions) -> *Pair {
    pair := New(Pair);
    pair.network = loopback_network(seed);
    pair.network.default_conditions = conditions;
    pair.a = loopback_listen(pair.network, "a");
    pair.b = loopback_client(pair.network, "b");
    pair.a_peer = pair.a.connect(*pair.a, "b");
    pair.b_peer = pair.b.connect(*pair.b, "a");
    conn_init(*pair.conn_a, 1200);
    conn_init(*pair.conn_b, 1200);

    return pair;
}

destroy_pair :: (pair: *Pair) {
    conn_free(*pair.conn_a);
    conn_free(*pair.conn_b);
    close(*pair.a);
    close(*pair.b);
    free_loopback(pair.network);
    free(pair);
}

// Moves time forward one step: deliver, receive on both sides, flush on both sides. `on_a` and `on_b`
// see each message that arrived.
step :: (pair: *Pair, dt: float64 = 0.01) {
    pair.now += dt;
    loopback_advance(pair.network, dt);

    event: Transport_Event;

    while poll(*pair.a, *event) {
        if event.kind == .PACKET conn_receive(*pair.conn_a, pair.now, event.data);
    }

    while poll(*pair.b, *event) {
        if event.kind == .PACKET conn_receive(*pair.conn_b, pair.now, event.data);
    }

    conn_flush(*pair.conn_a, pair.now, *pair.a, pair.a_peer);
    conn_flush(*pair.conn_b, pair.now, *pair.b, pair.b_peer);
}

reliable_messages_arrive_once_and_in_order_despite_loss :: (t: *Test) {
    pair := make_pair(7, .{ latency = 0.03, jitter = 0.02, loss = 0.2, duplicate = 0.1, reorder = 0.2 });

    defer destroy_pair(pair);

    received: [..] s32;

    defer array_free(received);

    sent := 0;

    for 1..600 {
        if sent < 200 {
            value := cast(s32) sent;
            conn_send_reliable(*pair.conn_a, .{ 4, cast(*u8) *value }, pair.now);
            sent += 1;
        }

        step(pair);

        for m: pair.conn_b.inbox {
            assert(m.reliable);
            bytes := message_bytes(*pair.conn_b, m);
            array_add(*received, (cast(*s32) bytes.data).*);
        }

        clear_inbox(*pair.conn_b);
        clear_inbox(*pair.conn_a);
    }

    assert(received.count == 200, "received %", received.count);
    for received assert(it == cast(s32) it_index, "message % arrived as %", it_index, it);

    assert(pair.network.stats.dropped > 0 && pair.network.stats.duplicated > 0 && pair.network.stats.reordered > 0);
    assert(pair.conn_a.stats.resends > 0);
    assert(pair.conn_a.stats.rtt > 0.04 && pair.conn_a.stats.rtt < 0.4);
    assert(pair.conn_a.out_reliable.count == 0);
} @test

big_reliable_and_unreliable_messages_are_split_and_joined :: (t: *Test) {
    pair := make_pair(3, .{ latency = 0.02 });

    defer destroy_pair(pair);

    big: [..] u8;

    defer array_free(big);
    for 0..9999 array_add(*big, cast,trunc(u8) (it * 7));

    conn_send_reliable(*pair.conn_a, big, pair.now);
    conn_send_unreliable(*pair.conn_a, big);

    reliable_ok := false;
    unreliable_ok := false;

    for 1..60 {
        step(pair);

        for m: pair.conn_b.inbox {
            bytes := message_bytes(*pair.conn_b, m);
            same := bytes.count == big.count && memcmp(bytes.data, big.data, big.count) == 0;
            if m.reliable reliable_ok = same;
            else unreliable_ok = same;
        }

        clear_inbox(*pair.conn_b);
    }

    assert(reliable_ok && unreliable_ok);
    assert(pair.conn_a.stats.fragments_out == 10 && pair.conn_b.stats.fragments_in == 10);
} @test

a_lost_fragment_drops_the_whole_unreliable_message :: (t: *Test) {
    pair := make_pair(11, .{ latency = 0.01, loss = 0.5 });

    defer destroy_pair(pair);

    big: [..] u8;

    defer array_free(big);
    for 0..4999 array_add(*big, cast,trunc(u8) it);

    arrived := 0;

    for 1..100 {
        conn_send_unreliable(*pair.conn_a, big);
        step(pair);

        for m: pair.conn_b.inbox {
            bytes := message_bytes(*pair.conn_b, m);
            assert(bytes.count == big.count && memcmp(bytes.data, big.data, big.count) == 0, "a message arrived damaged");
            arrived += 1;
        }

        clear_inbox(*pair.conn_b);
    }

    // With half the packets lost, a six-fragment message rarely survives, but it must never arrive wrong.
    assert(arrived < 30);
} @test

rtt_and_loss_are_estimated :: (t: *Test) {
    pair := make_pair(5, .{ latency = 0.05, loss = 0.1 });

    defer destroy_pair(pair);

    for 1..800 {
        conn_send_unreliable(*pair.conn_a, .[1, 2, 3]);
        conn_send_unreliable(*pair.conn_b, .[1, 2, 3]);
        step(pair);
        clear_inbox(*pair.conn_a);
        clear_inbox(*pair.conn_b);
    }

    assert(approx_equal(pair.conn_a.stats.rtt, 0.1, 0.03), "rtt %", pair.conn_a.stats.rtt);
    assert(pair.conn_a.stats.loss > 0.03 && pair.conn_a.stats.loss < 0.3, "loss %", pair.conn_a.stats.loss);
} @test

a_lost_packet_does_not_stall_more_reliable_messages_than_the_window_holds :: (t: *Test) {
    pair := make_pair(3, .{ latency = 0.05 });

    defer destroy_pair(pair);

    // Start close to the end of the 16-bit ids, so that the messages sent run across the wrap.
    pair.conn_a.next_reliable_id = 65000;
    pair.conn_b.in_next = 65000;

    total :: 3 * RELIABLE_WINDOW;
    payload: [70] u8;

    for 0..total - 1 {
        (cast(*s32) payload.data).* = cast(s32) it;
        conn_send_reliable(*pair.conn_a, payload, pair.now);
    }

    // The packets of the first flush are lost, the oldest message among them.
    set_conditions(*pair.a, .{ latency = 0.05, loss = 1 });
    step(pair);
    set_conditions(*pair.a, .{ latency = 0.05 });

    received := 0;

    for 1..1000 {
        step(pair);

        for m: pair.conn_b.inbox {
            value := (cast(*s32) message_bytes(*pair.conn_b, m).data).*;
            assert(value == received, "message % arrived as %", received, value);
            received += 1;
        }

        clear_inbox(*pair.conn_b);
    }

    assert(received == total, "received % of %", received, total);
    assert(pair.conn_a.out_reliable.count == 0 && pair.conn_b.in_stash.count == 0);
} @test
