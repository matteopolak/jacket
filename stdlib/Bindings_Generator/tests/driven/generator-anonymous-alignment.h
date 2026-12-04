struct __attribute__((aligned(16))) Wide {
    union {
        struct {
            long long first;
            long long second;
        };
        char bytes[16];
    };
};
