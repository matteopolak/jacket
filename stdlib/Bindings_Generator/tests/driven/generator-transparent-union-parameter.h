// A union marked `transparent_union` is passed as its first member, so a parameter of its type takes that member's
// type, as glibc's socket calls take `__SOCKADDR_ARG` under `_GNU_SOURCE`.
struct address { unsigned short family; char data[14]; };
struct address_in { unsigned short family; unsigned short port; unsigned int host; };

typedef union {
    struct address *__restrict plain;
    struct address_in *__restrict in;
} address_arg __attribute__((__transparent_union__));

typedef union { int number; float real; } ordinary;

int connect_to(int socket, address_arg address, unsigned int length);
int keep_ordinary(ordinary value);
