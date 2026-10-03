typedef struct Overlapped Overlapped;

// `count` and `overlapped` are optional and trail the list.
int fetch(void *buffer, unsigned size, unsigned *count, Overlapped *overlapped);

// `overlapped` is optional, but `flags` after it is not a pointer, so no default.
int flagged(Overlapped *overlapped, unsigned flags);

// `size` is optional but not a pointer, so `count` before it has no default either.
int sized(unsigned *count, unsigned size);

// `buffer` is optional, `size` is not: only the argument after the last required one can take a default.
int plain(void *buffer, unsigned size, Overlapped *overlapped);
