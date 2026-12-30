C :: #import "Compiler";

#placeholder Body;
body_scope :: #code Body;
qsort :: (base: *void, count: u64, width: u64, compare: (*void, *void) -> s32 #c_call) #foreign;

compare :: (left: *void, right: *void) -> s32 #c_call {
    #insert Body;
}

values: [3] s32 = .[3, 1, 2];

// Nothing between the two calls waits for the compiler, which has yet to read the added string when C needs `compare`.
#run,stallable {
    C.add_build_string("Body :: \"return (cast(*s32) left).* - (cast(*s32) right).*;\";", -1, body_scope);
    qsort(values.data, 3, size_of(s32), compare);
}

main :: () {}
