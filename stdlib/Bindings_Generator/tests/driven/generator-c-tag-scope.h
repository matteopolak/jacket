struct holder {
    const struct shared_tag *pointer;
};

struct shared_tag {
    int value;
};

struct user {
    struct shared_tag tag;
};
