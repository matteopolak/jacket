struct Wide {
    union {
        struct {
            int first;
            int second;
        };
        char bytes[8];
    };
    _Alignas(16) long long last;
};
