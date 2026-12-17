// A positional struct literal takes its type from a polymorphic parameter (`array_add`) or an
// ordinary procedure argument.
#import "Basic";

Span :: struct {
    start: int;
    end: int;
    kind: int;
    weight := 7;
}

total :: (span: Span) -> int {
    return span.start + span.end + span.kind + span.weight;
}

main :: () {
    spans: [..] Span;

    array_add(*spans, .{ 1, 2, 3, 7 });
    array_add(*spans, .{ 4, 5, 6, 8 });

    assert(spans.count == 2);
    assert(spans[0].weight == 7);
    assert(spans[1].weight == 8);
    assert(total(.{ 1, 2, 3, 7 }) == 13);

    print("ok\n");
}
// Cites: [@jblow-stream-2025-03-19-macrodata-refinement, 0:22:57], [@andreherman-2026-11-18-pong-from-scratch-jai-1, 0:45:40]
