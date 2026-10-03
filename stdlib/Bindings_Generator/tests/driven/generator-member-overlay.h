/* A union of two halves, as in a Windows overlapped structure. */
struct overlapped {
    unsigned long long internal;
    union {
        struct {
            unsigned int low;
            unsigned int high;
        };
        void *pointer;
    };
    unsigned int tail;
};

struct small {
    unsigned char a;
    unsigned char b;
};
