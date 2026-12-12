typedef void (*handler_fn)(int);

struct action {
    union {
        handler_fn handler;
        void (*detailed)(int, void *);
    } action_u;
    int flags;
};
#define act_handler action_u.handler
#define act_detailed action_u.detailed

struct times {
    long pad;
    struct {
        long seconds;
        long nanos;
    } stamp;
};
#define times_seconds stamp.seconds
#define times_nanos stamp.nanos

// Packed: the aliased members are as aligned as the record.
#pragma pack(push, 4)
struct packed_conf {
    int length;
    union {
        char *buffer;
        void *request;
    } conf_u;
};
#pragma pack(pop)
#define conf_buffer conf_u.buffer

// A member that exists keeps its own meaning.
struct taken {
    union {
        int whole;
    } taken_u;
    int whole;
};
#define whole taken_u.whole
#define unknown_member taken_u.unknown
#define unknown_record absent.whole

// The seconds of a timestamp name the whole timestamp, as `st_mtime` does in `struct stat`.
struct timestamp {
    long tv_sec;
    long tv_nsec;
};
struct file_info {
    long size;
    struct timestamp mtim;
};
#define mtime mtim.tv_sec

// An unnamed timestamp has no type to name: the alias stays the seconds.
struct unnamed_info {
    struct {
        int tv_sec;
        int tv_usec;
    } born;
};
#define born_time born.tv_sec
