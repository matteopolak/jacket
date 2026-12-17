// test: only(.WINDOWS)
// `OVERLAPPED.Offset64` is the whole file offset: it shares its bytes with `Offset` and `OffsetHigh`.
#import "Basic";
W :: #import "Windows";

main :: () {
    operation: W.OVERLAPPED;

    operation.Offset64 = cast(u64) 0x1122334455667788;
    assert(operation.Offset == 0x55667788, "the low half is the first 32 bits");
    assert(operation.OffsetHigh == 0x11223344, "the high half is the last 32 bits");

    operation.Offset = 0xaabbccdd;
    operation.OffsetHigh = 0x1;
    assert(operation.Offset64 == 0x1_aabbccdd, "the halves read back as one offset");

    operation.Offset64 += 0x100;
    assert(operation.Offset == 0xaabbcddd && operation.OffsetHigh == 1, "an update of the offset carries into the halves");

    assert(size_of(W.OVERLAPPED) == 32, "the added member does not change the size");
    assert(offset_of(W.OVERLAPPED, "Internal") == 0 && offset_of(W.OVERLAPPED, "hEvent") == 24, "the other members keep their places");
}

// Ours: Windows binding generated from the headers and metadata
//= exit 0
