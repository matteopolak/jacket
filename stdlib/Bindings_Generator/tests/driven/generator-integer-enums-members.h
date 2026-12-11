// A record whose member is named for its record's first letter and a word (`d_type` of `dent`) has the macros under
// the initials (`DT_*`) as its values, written as macros.
struct dent {
    unsigned long d_ino;
    unsigned char d_type;
    unsigned char d_flag;
};

#define DT_UNKNOWN 0
#define DT_FIFO 1
#define DT_CHR 2
#define DT_DIR 4
#define DT_BLK 6
#define DT_REG 8
#define DT_LNK 10

// The same member of another record takes the same enum.
struct dent64 {
    unsigned char d_type;
};

// A C enum of anonymous values is that member's type, with the member's width.
enum {
    TK_NONE = 0,
    TK_LEAF = 1,
    TK_BRANCH = 2,
};

struct tnode {
    unsigned char t_kind;
};

// A first word of two letters is no record initial.
struct dent_pair {
    unsigned char dd_type;
};

// Macros that share a value are not one set of values.
struct pnode {
    unsigned char p_type;
};

#define PT_A 1
#define PT_B 1
#define PT_C 2

// Two members with different names stand for the same prefix: it is nobody's.
struct edyn {
    int e_tag;
    int e_type;
};

#define ET_A 1
#define ET_B 2
#define ET_C 3

// Members of another size than the macros' values allow stay integers.
struct qnode {
    unsigned char q_size;
};

#define QS_A 1
#define QS_B 2
#define QS_C 300

// Initials that another header's macros happen to share are not its values.
struct eproc {
    int e_flag;
};
