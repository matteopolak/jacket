struct icmp_like {
    int type;
    union {
        int ptr;
        struct idseq { short id; short seq; } ih_idseq;
    } hun;
};
