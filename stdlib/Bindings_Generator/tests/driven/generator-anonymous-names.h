struct Entry {
    union {
        struct {
            unsigned int low : 31;
            unsigned int high : 1;
        };
        unsigned int whole;
    };
    union {
        unsigned int offset;
        struct {
            unsigned int low_part : 31;
            unsigned int high_part : 1;
        };
    };
};
