// An overlay on a member declared after it.
Packet :: struct {
    #overlay (storage) alternate: *void;
    storage: *u64;
    discriminator: u32;
}

#assert offset_of(Packet, "alternate") == 0;
#assert offset_of(Packet, "storage") == 0;
#assert offset_of(Packet, "discriminator") == size_of(*u64);
#assert size_of(Packet) == 2 * size_of(*u64);

libc :: #library,system "c";

#import "internal/libc";

abort :: c_abort;

main :: () {
    payload: u64 = 19;
    packet: Packet;
    packet.storage = *payload;
    if packet.alternate != *payload abort();

    packet.alternate = null;
    if packet.storage != null abort();
}

// Ours: checks our binding support modules

//= exit 0
