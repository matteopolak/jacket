// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// Native SDK ABI constants, independently checked against glibc public headers.
#if OS != .WINDOWS P :: #import "POSIX";
T :: #import "Thread";

#if OS == .LINUX && ARCHITECTURE == .X86 {
    // glibc's i386 headers: 4-byte pthread_t, 4-aligned records.
    #assert size_of(P.pthread_t) == 4;
    #assert align_of(P.pthread_t) == 4;
    #assert size_of(P.sem_t) == 16;
    #assert align_of(P.sem_t) == 4;
    #assert size_of(P.pthread_cond_t) == 48;
    #assert align_of(P.pthread_cond_t) == 4;
    #assert size_of(P.pthread_mutex_t) == 24;
    #assert align_of(P.pthread_mutex_t) == 4;
    #assert size_of(P.pthread_mutexattr_t) == 4;
    #assert align_of(P.pthread_mutexattr_t) == 4;
    #assert size_of(T.Mutex) >= size_of(P.pthread_mutex_t);
} else #if OS == .LINUX {
    #assert size_of(P.pthread_t) == 8;
    #assert align_of(P.pthread_t) == 8;
    #assert size_of(P.sem_t) == 32;
    #assert align_of(P.sem_t) == 8;
    #assert size_of(P.pthread_cond_t) == 48;
    #assert align_of(P.pthread_cond_t) == 8;

    #if CPU == .ARM64 {
        #assert size_of(P.pthread_mutex_t) == 48;
        #assert size_of(P.pthread_mutexattr_t) == 8;
        #assert align_of(P.pthread_mutexattr_t) == 4;
    } else {
        #assert size_of(P.pthread_mutex_t) == 40;
        #assert size_of(P.pthread_mutexattr_t) == 4;
        #assert align_of(P.pthread_mutexattr_t) == 4;
    }

    #assert align_of(P.pthread_mutex_t) == 8;
    #assert size_of(T.Mutex) >= size_of(P.pthread_mutex_t);
}

main :: () {}

// Ours: C ABI layout of the host thread library, checked against its headers
//= stdout
//= stderr
