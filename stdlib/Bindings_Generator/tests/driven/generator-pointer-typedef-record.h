typedef struct {
    int first;
    int second;
} *anonymous_handle;

struct uses_handle {
    anonymous_handle handle;
};
