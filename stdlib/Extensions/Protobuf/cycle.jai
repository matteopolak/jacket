// A message holds its children through pointers, so one can contain itself, and writing it would never end.

#scope_module

// One message being written. Each lives in the frame that follows it.
Message_Link :: struct {
    address: *void;
    type: Type;
    above: *Message_Link;
    mark: *Message_Link; // the link at the highest power of two depth so far
    depth: s64;
}

Message_Chain :: struct {
    top: *Message_Link;
    cyclic: bool; // a message that contains itself was found
    after_cycle: s64; // messages followed since then
}

// The binary writer's chain. `encode`, `size` and the decoders start a new one.
#add_context protobuf_chain: Message_Chain;

// Down a chain that does not end, the messages repeat with some period, so comparing each link with one marked
// ancestor, moved at every power of two, finds it (Brent's method) at a constant cost per link. The writers that
// fail stop there. The text writer goes on, so it then compares every link with all those above it, which cuts
// each way back where it closes; densely linked messages have more ways through them than can be written, and
// `FOLLOWED_AFTER_CYCLE_LIMIT` ends those.
FOLLOWED_AFTER_CYCLE_LIMIT :: 100000;

// Returns true to go into the message, after which the caller sets `chain.top` back to `link.above`.
follow_message :: (chain: *Message_Chain, link: *Message_Link) -> bool {
    same :: (a: *Message_Link, b: *Message_Link) -> bool {
        return a.address == b.address && a.type == b.type;
    }

    above := chain.top;

    link.above = above;
    link.depth = ifx above then above.depth + 1 else 1;

    if chain.cyclic {
        if chain.after_cycle >= FOLLOWED_AFTER_CYCLE_LIMIT return false;

        ancestor := above;

        while ancestor {
            if same(ancestor, link) return false;
            ancestor = ancestor.above;
        }

        chain.after_cycle += 1;
    } else if above && same(above.mark, link) {
        chain.cyclic = true;
        return false;
    }

    link.mark = ifx (link.depth & (link.depth - 1)) == 0 then link else above.mark;
    chain.top = link;

    return true;
}
