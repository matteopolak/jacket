typedef struct __attribute__((aligned(16))) Whole { long long low, high; } Whole;
typedef struct Member { _Alignas(16) long long low; long long high; } Member;
typedef struct Pair { long long low, high; } Pair;
typedef struct __attribute__((aligned(8))) Words { int low, high; } Words;
typedef struct __attribute__((aligned(64))) Padded { char tag; int value; } Padded;
typedef struct __attribute__((aligned(16))) Holder { Whole whole; } Holder;
typedef union __attribute__((aligned(16))) Either { int number; char text[20]; } Either;
typedef struct __attribute__((packed, aligned(4))) Packed { char tag; int value; short rest; } Packed;
typedef struct __attribute__((aligned(16))) Nameless { union { int a; float b; }; int c; } Nameless;
typedef struct Outer { int first; struct { int x; } __attribute__((aligned(32))) inner; } Outer;
typedef struct Table { void (*visit)(Words value); } Table;

void take_whole(int first, Whole value);
