// test: only(.LINUX)
// Under a debugger the assert handler that attaches one also stops there. A child is traced by this program, which
// counts the trap signals it stops with.
// Ours: a failed assert stops under a tracing debugger
#import "Basic";
D :: #import "Debug"(USE_GRAPHICS = false);

libc :: #system_library "c";
fork :: () -> s32 #foreign libc;
waitpid :: (pid: s32, status: *s32, options: s32) -> s32 #foreign libc;
ptrace :: (request: s32, pid: s32, address: *void, data: *void) -> s64 #foreign libc;
_exit :: (code: s32) #foreign libc;

PTRACE_TRACEME :: 0;
PTRACE_CONT :: 7;
SIGTRAP :: 5;

main :: () {
    child := fork();

    assert(child >= 0);

    if child == 0 {
        ptrace(PTRACE_TRACEME, 0, null, null);
        D.break_assert(#location(), "stops here");
        _exit(0);
    }

    traps := 0;
    status: s32;

    while waitpid(child, *status, 0) == child && (status & 0xff) == 0x7f {
        if (status >> 8) == SIGTRAP traps += 1;
        ptrace(PTRACE_CONT, child, null, null);
    }

    print("traps %\n", traps);
}

//= stdout
//| traps 1
