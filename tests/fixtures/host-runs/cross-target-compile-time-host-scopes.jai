// `#run,host` written where the host compiler has no scope of its own: in a struct, beside a
// `using`, in inserted text and in a macro. It sees the file, and the host is the one asked.
#import "Basic";

host_is_native :: () -> bool {
    return OS == BUILD_OS && CPU == BUILD_CPU;
}

Machine :: struct {
    NATIVE :: #run,host host_is_native();
    native := #run,host host_is_native();
    #assert NATIVE;
}

Sized :: struct(N: int) {
    NATIVE :: #run,host host_is_native();
    #assert NATIVE;
}

Data :: struct {
    field: int;
}

ask :: () -> bool #expand {
    return #run,host host_is_native();
}

#insert "Inserted :: struct { NATIVE :: #run,host host_is_native(); }";

#assert Machine.NATIVE;
#assert Inserted.NATIVE;

main :: () {
    data: Data;

    using data;

    BESIDE_USING :: #run,host host_is_native();

    #assert BESIDE_USING;

    #insert "Local :: struct { NATIVE :: #run,host host_is_native(); } #assert Local.NATIVE;";

    machine: Machine;
    sized: Sized(1);

    assert(machine.native && ask());
    assert(#run,host host_is_native());
}
