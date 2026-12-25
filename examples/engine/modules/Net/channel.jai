// Reliability over datagrams.
//
// Every packet carries a sequence number, the newest sequence received from the other side and a
// 32-bit mask of the 32 before it (so an ack travels on whatever packet is going back anyway).
// From those the sender learns which packets arrived, estimates round-trip time and loss, and
// resends the reliable messages of packets that did not.
//
// Packet layout:
//
//   u8 kind (DATA, plus ACK_FLAG when the ack is valid)   u16 sequence   u16 ack   u32 ack bits   u8 ack delay (ms)
//   then items: u8 type, then
//     UNRELIABLE  varint length, bytes
//     RELIABLE    u16 message id, varint length, bytes (first byte: 0 whole, 1 part, 2 last part)
//     FRAGMENT    u16 group, u8 index, u8 count, varint length, bytes
//
// Reliable messages are delivered once and in order. Unreliable messages are delivered at most
// once, in whatever order they come. A message too big for a packet is split: reliable ones into
// ordered parts, unreliable ones into fragments that are dropped together if any is lost.
//
// The receiver keeps early reliable messages only up to `RELIABLE_WINDOW` ids past the one it waits
// for, so the sender holds later ones back until the oldest unacknowledged message is acknowledged.

// The first byte of a packet.
Packet_Kind :: enum u8 {
    CONNECT :: 1;
    ACCEPT :: 2;
    REJECT :: 3;
    DATA :: 4;
    DISCONNECT :: 5;
}

// Set in a data packet's first byte when its ack fields mean something.
ACK_FLAG: u8 : 0x80;

// Size of the data packet header.
PACKET_HEADER :: 10;

// Payload bytes in one fragment.
FRAGMENT_CHUNK :: 1000;

// Most packets sent between flushes.
MAX_PACKETS_PER_FLUSH :: 16;

// How many ids past the oldest unacknowledged reliable message may be on the way.
RELIABLE_WINDOW :: 512;

Item_Type :: enum u8 {
    UNRELIABLE :: 1;
    RELIABLE :: 2;
    FRAGMENT :: 3;
}

// A reliable message waiting to be acknowledged.
Reliable_Out :: struct {
    id: u16;
    data: [] u8;
    last_sent: float64;
    sends: s32;
}

// A reliable message that arrived ahead of its turn.
Reliable_In :: struct {
    id: u16;
    data: [] u8;
}

// What was sent in a packet, remembered until it is acknowledged.
Sent_Packet :: struct {
    active: bool;
    sequence: u16;
    time: float64;
    reliable_count: s32;
    reliable_ids: [16] u16;
    tag: u32; // caller's label (the snapshot tick), reported when the packet is acked
}

// The pieces of one fragmented message as they arrive.
Fragment_Assembly :: struct {
    group: s32 = -1;
    count: s32;
    received: s32;
    seen: [8] u32; // bit per fragment
    bytes: [..] u8;
    last_length: s32;
    last_touched: float64;
}

// A message that came in.
Inbound :: struct {
    reliable: bool;
    start: s64; // into Conn.inbox_bytes
    length: s64;
}

// Counters for one connection, shown in the editor's network panel.
Net_Stats :: struct {
    rtt: float; // seconds, smoothed
    jitter: float;
    loss: float; // fraction of sent packets that were not acknowledged
    bytes_out: s64;
    bytes_in: s64;
    packets_out: s64;
    packets_in: s64;
    packets_lost: s64;
    packets_acked: s64;
    packets_duplicate: s64;
    resends: s64; // reliable messages sent again
    reliable_sent: s64;
    reliable_delivered: s64;
    snapshots_sent: s64;
    snapshots_received: s64;
    entities_sent: s64;
    fragments_out: s64;
    fragments_in: s64;
    snapshot_bytes_out: s64;
    max_snapshot_bytes: s64;
}

// The state of one connection's packet stream.
Conn :: struct {
    local_sequence: u16;
    remote_sequence: u16;
    received_any: bool;
    received_bits: u32;
    recent: [256] s32;
    sent: [256] Sent_Packet;

    out_reliable: [..] Reliable_Out;
    next_reliable_id: u16;
    in_next: u16;
    in_stash: [..] Reliable_In;
    reassembly: [..] u8;

    out_items: Byte_Writer; // unreliable items waiting for the next flush
    out_fragment_group: u16;
    fragments: [4] Fragment_Assembly;

    inbox: [..] Inbound;
    inbox_bytes: [..] u8;

    rtt_valid: bool;
    last_receive: float64;
    last_send: float64;
    last_remote_arrival: float64;
    unacked_receive: bool; // something arrived since we last sent

    acked_tags: [..] u32; // tags of packets acknowledged since the last `take_acked`
    acked_reliable: [..] u16; // reliable message ids acknowledged since the last call

    stats: Net_Stats;
    mtu: s32 = 1200;
    allocator: Allocator; // where the connection's own memory comes from
}

// A connection for packets of at most `mtu` bytes.
conn_init :: (c: *Conn, mtu: s32) {
    c.mtu = mtu;
    c.allocator = context.allocator;
    for *c.recent it.* = -1;
}

// Releases everything the connection holds.
conn_free :: (c: *Conn) {
    push_allocator(c.allocator);

    for c.out_reliable free(it.data.data);
    for c.in_stash free(it.data.data);
    for *c.fragments array_free(it.bytes);

    array_free(c.out_reliable);
    array_free(c.in_stash);
    array_free(c.reassembly);
    array_free(c.out_items.data);
    array_free(c.inbox);
    array_free(c.inbox_bytes);
    array_free(c.acked_tags);
    array_free(c.acked_reliable);
    c.* = .{};
}

// Whether sequence `a` is newer than `b`, allowing for wraparound.
sequence_newer :: inline (a: u16, b: u16) -> bool {
    return (a > b && a - b <= 32768) || (b > a && b - a > 32768);
}

// Queues a message that must arrive, once, in order with the other reliable messages. Returns its
// id (for a split message, the id of its last part), which `take_acked_reliable` reports once the
// other side has certainly delivered it.
conn_send_reliable :: (c: *Conn, bytes: [] u8, now: float64) -> u16 {
    push_allocator(c.allocator);
    chunk: s64 = c.mtu - PACKET_HEADER - 16;

    if bytes.count <= chunk {
        queue_reliable(c, 0, bytes);
        return c.next_reliable_id - 1;
    }

    offset := 0;

    while offset < bytes.count {
        piece := min(chunk, bytes.count - offset);
        last := offset + piece >= bytes.count;
        queue_reliable(c, ifx last then cast(u8) 2 else cast(u8) 1, bytes_view(bytes, offset, piece));
        offset += piece;
    }

    return c.next_reliable_id - 1;
}

// Queues a message that may be lost or arrive out of order. Big ones are split into fragments.
conn_send_unreliable :: (c: *Conn, bytes: [] u8) {
    push_allocator(c.allocator);

    if bytes.count + 8 <= c.mtu - PACKET_HEADER {
        // Items are written whole so a flush can pack several into one packet.
        put_u8(*c.out_items, cast(u8) Item_Type.UNRELIABLE);
        put_varint(*c.out_items, cast(u64) bytes.count);
        put_bytes(*c.out_items, bytes);

        return;
    }

    count := (bytes.count + FRAGMENT_CHUNK - 1) / FRAGMENT_CHUNK;

    assert(count <= 255, "message too large to fragment");
    group := c.out_fragment_group;

    c.out_fragment_group += 1;

    for 0..count - 1 {
        piece := bytes_view(bytes, it * FRAGMENT_CHUNK, min(FRAGMENT_CHUNK, bytes.count - it * FRAGMENT_CHUNK));

        put_u8(*c.out_items, cast(u8) Item_Type.FRAGMENT);
        put_u16(*c.out_items, group);
        put_u8(*c.out_items, cast(u8) it);
        put_u8(*c.out_items, cast(u8) count);
        put_varint(*c.out_items, cast(u64) piece.count);
        put_bytes(*c.out_items, piece);
        c.stats.fragments_out += 1;
    }
}

// Builds and sends packets: reliable messages that are due (new ones, or old ones not acked in
// time), then the queued unreliable items. With nothing to say it still sends an empty packet now
// and then so the other side hears acks and knows we are alive. `tag` labels the packets, and is
// handed back by `take_acked` when one of them is acknowledged.
conn_flush :: (c: *Conn, now: float64, t: *Transport, peer: Peer, tag: u32 = 0, keepalive := 0.25) {
    push_allocator(c.allocator);
    packets := 0;
    pending := c.out_items.data;
    cursor := 0;

    while packets < MAX_PACKETS_PER_FLUSH {
        due := false;

        for *c.out_reliable {
            if !in_send_window(c, it) break;

            if reliable_is_due(c, it, now) {
                due = true;
                break;
            }
        }

        more_unreliable := cursor < pending.count;
        needs_ack := c.unacked_receive && now - c.last_send >= 0.04;
        idle := now - c.last_send >= keepalive;

        if !due && !more_unreliable && !needs_ack && !idle break;
        if packets > 0 && !due && !more_unreliable break;

        w: Byte_Writer;
        w.data.allocator = temp;
        write_header(c, *w, now);
        budget := c.mtu - w.data.count;

        record := *c.sent[c.local_sequence % 256];

        account_overwritten(c, record);
        record.* = .{ active = true, sequence = c.local_sequence, time = now, tag = tag };

        // Reliable messages first.
        for *m: c.out_reliable {
            if record.reliable_count >= 16 || !in_send_window(c, m) break;
            if !reliable_is_due(c, m, now) continue;

            size := 1 + 2 + 3 + m.data.count;
            if size > budget break;

            put_u8(*w, cast(u8) Item_Type.RELIABLE);
            put_u16(*w, m.id);
            put_varint(*w, cast(u64) m.data.count);
            put_bytes(*w, m.data);
            budget -= size;

            if m.sends > 0 c.stats.resends += 1;

            m.sends += 1;
            m.last_sent = now;
            record.reliable_ids[record.reliable_count] = m.id;
            record.reliable_count += 1;
        }

        // Then whole unreliable items that still fit.
        while cursor < pending.count {
            item_start := cursor;
            item_size := unreliable_item_size(pending, cursor);

            if item_size > budget break;

            put_bytes(*w, bytes_view(pending, item_start, item_size));
            budget -= item_size;
            cursor += item_size;
        }

        t.send(t, peer, w.data);

        c.stats.bytes_out += w.data.count;
        c.stats.packets_out += 1;
        c.local_sequence += 1;
        c.last_send = now;
        c.unacked_receive = false;
        packets += 1;
    }

    // Whatever did not fit this time waits for the next flush.
    if cursor >= pending.count {
        c.out_items.data.count = 0;
    } else {
        remaining := pending.count - cursor;
        memcpy(pending.data, pending.data + cursor, remaining);
        c.out_items.data.count = remaining;
    }
}

// Processes a data packet: acknowledgements, then the messages in it (see `conn_next`).
// Returns false for a packet that is damaged or a duplicate.
conn_receive :: (c: *Conn, now: float64, packet: [] u8) -> bool {
    push_allocator(c.allocator);
    r := reader_of(packet);

    first := get_u8(*r);

    if (first & 0x7F) != cast(u8) Packet_Kind.DATA return false;

    has_ack := (first & ACK_FLAG) != 0;

    sequence := get_u16(*r);
    ack := get_u16(*r);
    ack_bits := get_fixed32(*r);
    ack_delay := get_u8(*r);

    if r.failed return false;

    c.stats.bytes_in += packet.count;
    c.stats.packets_in += 1;

    // A duplicate of a packet we already processed.
    if c.recent[sequence % 256] == cast(s32) sequence {
        c.stats.packets_duplicate += 1;
        return false;
    }

    c.recent[sequence % 256] = cast(s32) sequence;

    if !c.received_any || sequence_newer(sequence, c.remote_sequence) {
        if c.received_any {
            shift := cast(u32) (sequence - c.remote_sequence);
            if shift >= 32 c.received_bits = 0;
            else c.received_bits <<= shift;
            if shift <= 32 && shift > 0 c.received_bits |= cast(u32) 1 << (shift - 1);
        }

        c.remote_sequence = sequence;
        c.received_any = true;
        c.last_remote_arrival = now;
    } else {
        behind := cast(u32) (c.remote_sequence - sequence);
        if behind >= 1 && behind <= 32 c.received_bits |= cast(u32) 1 << (behind - 1);
    }

    c.last_receive = now;
    c.unacked_receive = true;

    if has_ack process_acks(c, now, ack, ack_bits, cast(float) ack_delay / 1000);

    while more(*r) {
        type := get_u8(*r);

        if type == cast(u8) Item_Type.UNRELIABLE {
            bytes := get_block(*r);
            if r.failed return false;
            push_inbound(c, false, bytes);
        } else if type == cast(u8) Item_Type.RELIABLE {
            id := get_u16(*r);
            bytes := get_block(*r);
            if r.failed return false;
            receive_reliable(c, id, bytes);
        } else if type == cast(u8) Item_Type.FRAGMENT {
            group := get_u16(*r);
            index := get_u8(*r);
            count := get_u8(*r);
            bytes := get_block(*r);

            if r.failed return false;

            receive_fragment(c, now, group, index, count, bytes);
        } else {
            return false;
        }
    }

    return !r.failed;
}

// The packets acknowledged since the last call, by tag.
take_acked :: (c: *Conn) -> [] u32 {
    result: [] u32 = temp_copy(c.acked_tags);
    c.acked_tags.count = 0;
    return result;
}

// The reliable message ids acknowledged since the last call.
take_acked_reliable :: (c: *Conn) -> [] u16 {
    result: [..] u16;
    result.allocator = temp;
    for c.acked_reliable array_add(*result, it);

    c.acked_reliable.count = 0;

    return result;
}

// Forgets the messages already handed out (call after processing them).
clear_inbox :: (c: *Conn) {
    c.inbox.count = 0;
    c.inbox_bytes.count = 0;
}

// The bytes of message `i` of the inbox.
message_bytes :: (c: *Conn, m: Inbound) -> [] u8 {
    return bytes_view(c.inbox_bytes, m.start, m.length);
}

// Time to wait for an ack before resending a reliable message.
resend_timeout :: (c: *Conn) -> float64 {
    if !c.rtt_valid return 0.25;
    return max(0.03, cast(float64) (c.stats.rtt * 1.25 + c.stats.jitter * 3));
}

#scope_file

temp_copy :: (items: [] u32) -> [] u32 {
    result: [..] u32;
    result.allocator = temp;
    array_resize(*result, items.count, initialize = false);
    if items.count memcpy(result.data, items.data, items.count * size_of(u32));

    return result;
}

queue_reliable :: (c: *Conn, flag: u8, bytes: [] u8) {
    copy: [] u8;
    copy.count = bytes.count + 1;
    copy.data = alloc(copy.count);
    copy[0] = flag;
    if bytes.count memcpy(copy.data + 1, bytes.data, bytes.count);

    array_add(*c.out_reliable, .{ id = c.next_reliable_id, data = copy });
    c.next_reliable_id += 1;
    c.stats.reliable_sent += 1;
}

// Whether the receiver is sure to keep this message when it arrives. It waits for no id older than
// our oldest unacknowledged one (`out_reliable` is in id order).
in_send_window :: (c: *Conn, m: *Reliable_Out) -> bool {
    return m.id - c.out_reliable[0].id <= RELIABLE_WINDOW;
}

// Whether a reliable message has not been sent yet, or was sent and not acknowledged in time.
reliable_is_due :: (c: *Conn, m: *Reliable_Out, now: float64) -> bool {
    return m.sends == 0 || now - m.last_sent >= resend_timeout(c);
}

write_header :: (c: *Conn, w: *Byte_Writer, now: float64) {
    first: u8 = cast(u8) Packet_Kind.DATA;
    if c.received_any first |= ACK_FLAG;

    put_u8(w, first);
    put_u16(w, c.local_sequence);
    put_u16(w, c.remote_sequence);
    put_fixed32(w, c.received_bits);

    delay := (now - c.last_remote_arrival) * 1000;

    put_u8(w, cast(u8) clamp(delay, 0, 255));
}

// Size of the unreliable or fragment item starting at `cursor` in the pending bytes.
unreliable_item_size :: (pending: [] u8, cursor: s64) -> s64 {
    r := reader_of(bytes_view(pending, cursor, pending.count - cursor));
    type := get_u8(*r);

    if type == cast(u8) Item_Type.FRAGMENT {
        get_bytes(*r, 4);
    }

    get_block(*r);

    return r.position;
}

// A packet slot being reused while its packet was never acknowledged: it was lost.
account_overwritten :: (c: *Conn, record: *Sent_Packet) {
    if record.active {
        c.stats.packets_lost += 1;
        update_loss(c);
    }
}

update_loss :: (c: *Conn) {
    total := c.stats.packets_lost + c.stats.packets_acked;
    if total > 0 c.stats.loss = cast(float) c.stats.packets_lost / cast(float) total;
}

process_acks :: (c: *Conn, now: float64, ack: u16, bits: u32, delay: float) {
    // Only the newest packet's ack gives a clean round-trip sample; older ones may have waited.
    acknowledge(c, now, ack, delay, true);

    for 0..31 {
        if bits & (cast(u32) 1 << cast(u32) it) {
            acknowledge(c, now, ack - 1 - cast(u16) it, delay, false);
        }
    }
}

acknowledge :: (c: *Conn, now: float64, sequence: u16, delay: float, sample_rtt: bool) {
    record := *c.sent[sequence % 256];
    if !record.active || record.sequence != sequence return;

    record.active = false;
    c.stats.packets_acked += 1;
    update_loss(c);

    sample := cast(float) (now - record.time) - delay;
    if sample < 0.0001 sample = 0.0001;

    if !sample_rtt {
        // no estimate update
    } else if !c.rtt_valid {
        c.stats.rtt = sample;
        c.stats.jitter = sample / 2;
        c.rtt_valid = true;
    } else {
        c.stats.jitter = 0.75 * c.stats.jitter + 0.25 * abs(sample - c.stats.rtt);
        c.stats.rtt = 0.875 * c.stats.rtt + 0.125 * sample;
    }

    for i: 0..record.reliable_count - 1 {
        id := record.reliable_ids[i];

        array_add(*c.acked_reliable, id);

        // Kept in send order: resends go oldest first.
        acked := find_reliable_out(c, id);
        if acked >= 0 {
            free(c.out_reliable[acked].data.data);
            array_ordered_remove_by_index(*c.out_reliable, acked);
        }
    }

    if record.tag array_add(*c.acked_tags, record.tag);
}

// The index in `c.out_reliable` of the message with this id, or -1.
find_reliable_out :: (c: *Conn, id: u16) -> s64 {
    for c.out_reliable if it.id == id return it_index;
    return -1;
}

// Appends a delivered message to the inbox.
push_inbound :: (c: *Conn, reliable: bool, bytes: [] u8) {
    start := c.inbox_bytes.count;
    array_resize(*c.inbox_bytes, start + bytes.count, initialize = false);
    if bytes.count memcpy(c.inbox_bytes.data + start, bytes.data, bytes.count);
    array_add(*c.inbox, .{ reliable, start, bytes.count });
}

// Delivers reliable message `id` in order: early ones wait in the stash, repeats are dropped.
receive_reliable :: (c: *Conn, id: u16, bytes: [] u8) {
    ahead := cast,no_check(s16) (id - c.in_next);

    if ahead < 0 return; // already delivered

    if ahead > 0 {
        if ahead > RELIABLE_WINDOW return;
        for c.in_stash if it.id == id return;

        copy: [] u8;
        copy.count = bytes.count;
        copy.data = alloc(bytes.count);
        memcpy(copy.data, bytes.data, bytes.count);
        array_add(*c.in_stash, .{ id, copy });

        return;
    }

    deliver_reliable(c, bytes);
    c.in_next += 1;

    // Messages that were waiting for this one.
    progressed := true;

    while progressed {
        progressed = false;

        // The stash is only searched by id, so its order does not matter.
        for c.in_stash {
            if it.id == c.in_next {
                deliver_reliable(c, it.data);
                free(it.data.data);
                remove it;
                c.in_next += 1;
                progressed = true;
                break;
            }
        }
    }
}

// Hands a reliable message to the inbox, joining the parts of a split one.
deliver_reliable :: (c: *Conn, bytes: [] u8) {
    if !bytes.count return;

    flag := bytes[0];
    body := bytes_view(bytes, 1, bytes.count - 1);

    if flag == 0 {
        push_inbound(c, true, body);
    } else {
        old := c.reassembly.count;

        array_resize(*c.reassembly, old + body.count, initialize = false);
        if body.count memcpy(c.reassembly.data + old, body.data, body.count);

        if flag == 2 {
            push_inbound(c, true, c.reassembly);
            c.reassembly.count = 0;
        }
    }

    c.stats.reliable_delivered += 1;
}

receive_fragment :: (c: *Conn, now: float64, group: u16, index: u8, count: u8, bytes: [] u8) {
    if count == 0 || index >= count || count > 255 return;

    c.stats.fragments_in += 1;

    slot: *Fragment_Assembly;
    for *c.fragments if it.group == cast(s32) group slot = it;

    if !slot {
        // Reuse a free slot, else the stalest.
        for *c.fragments if it.group < 0 {
            slot = it;
            break;
        }

        if !slot {
            slot = *c.fragments[0];
            for *c.fragments if it.last_touched < slot.last_touched slot = it;
        }

        slot.group = cast(s32) group;
        slot.count = count;
        slot.received = 0;
        for *slot.seen it.* = 0;

        array_resize(*slot.bytes, count * FRAGMENT_CHUNK, initialize = false);
    }

    slot.last_touched = now;
    word := index / 32;
    bit := cast(u32) 1 << cast(u32) (index % 32);

    if slot.seen[word] & bit return;
    if bytes.count > FRAGMENT_CHUNK || count != slot.count return;

    slot.seen[word] |= bit;
    slot.received += 1;
    memcpy(slot.bytes.data + index * FRAGMENT_CHUNK, bytes.data, bytes.count);
    if index == count - 1 slot.last_length = cast(s32) bytes.count;

    if slot.received == slot.count {
        total := (slot.count - 1) * FRAGMENT_CHUNK + slot.last_length;
        push_inbound(c, false, bytes_view(slot.bytes, 0, total));
        slot.group = -1;
    }
}
