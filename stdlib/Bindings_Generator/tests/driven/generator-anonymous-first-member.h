typedef struct Info {
    union {
        unsigned oem_id;
        struct {
            unsigned short architecture;
            unsigned short reserved;
        };
    };
    unsigned page_size;
    void *minimum_address;
} Info;
