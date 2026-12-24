#pragma pack(push, 1)
typedef struct packed { unsigned a; unsigned b; unsigned char tail[]; } packed_t;
#pragma pack(pop)
typedef struct __attribute__((packed, aligned(4))) raised { char tag; int value; short rest; } raised_t;
