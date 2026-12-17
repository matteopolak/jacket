// Default Type values print as `void`, also as a record field: "void\n{void, 0}\n". Formatting must not mask a bad default.
#import "Basic";

Record :: struct {
    descriptor: Type;
    count: int;
}

main :: () {
    descriptor: Type;
    record: Record;
    print("%\n", descriptor);
    print("%\n", record);
}

// Ours: how jaic faults on invalid arguments at run time
//= stdout
//| void
//| {void, 0}
//= stderr
