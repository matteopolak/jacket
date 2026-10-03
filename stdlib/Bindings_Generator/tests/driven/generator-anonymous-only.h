struct anonymous_only {
    union {
        unsigned first;
        unsigned offset;
    };
    union {
        unsigned count;
        unsigned width;
    };
};
