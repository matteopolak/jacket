// A run inside an `#if` branch only the target program takes stays on the target compiler, which
// executes it on the machine doing the compiling: `sysconf` asks that machine's C library, with
// the constant names of the target's.
#if OS != BUILD_OS || CPU != BUILD_CPU {
    Q :: #import "System";

    processors :: #run Q.get_number_of_processors();
    #assert processors > 0;
}

main :: () {}
