// context.stack_trace lists the active procedures, innermost first. Each node holds the
// line of the call it is currently making.

depth_seen: u32;
names: [8] string;
lines: [8] u32;
count: int;

record :: () {
    node := context.stack_trace;
    while node {
        if node.info && count < 8 {
            names[count] = node.info.name;
            lines[count] = node.line_number;
            count += 1;
            depth_seen = node.call_depth;
        }

        node = node.next;
    }
}

inner :: (x: int) {
    if x == 0 {
        record();
    } else {
        inner(x - 1);
    }
}

main :: () {
    inner(1);
    // record's own node comes first, then inner (x == 0), inner (x == 1), main.
    if count != 4 exit(1);
    if names[0] != "record" exit(2);
    if names[1] != "inner" || lines[1] != 25 exit(3);
    if names[2] != "inner" || lines[2] != 27 exit(4);
    if names[3] != "main" || lines[3] != 32 exit(5);
    if depth_seen != 1 exit(6);
}

#import "Basic";
// Cites: [@jblow-stream-2020-07-23-compiler-lets-documenting, 0:24:50], [@nuno-afonso-2020-01-29-joy-programming-jai-part-10-contexts, 0:00:32]
