// test: only(.LINUX)
// The declarations are the ones of the CPU they are compiled for: records that hold `long`, `size_t` or a pointer have that
// CPU's size, and the system types come from the C library headers. The sizes are checked while compiling, so a check for
// another CPU (`jaic -check -target ...`) checks that CPU's declarations.
#import "Basic";
#import "Curl";

// `curl_blob` is a pointer, a `size_t` and an `unsigned int`; `fd_set` is 1024 bits whatever the word.
#assert size_of(curl_blob) == 3 * size_of(*void);
#assert size_of(fd_set) == 128;
#assert size_of(type_of(fd_set.__fds_bits[0])) == size_of(*void);
#assert size_of(socklen_t) == 4 && size_of(sockaddr) == 16;
#assert size_of(curl_off_t) == 8;

main :: () {
    print("ok\n");
}

// Ours: Curl binding layout checked against the C headers
//= stdout
//| ok
