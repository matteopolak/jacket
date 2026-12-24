typedef float mat4[16];
typedef mat4 transform;
typedef int numbers[];
typedef struct saved { long registers[8]; } jump_state[1];

void set_matrix(mat4 m);
void read_matrix(const mat4 m);
void alias(transform m);
int jump(jump_state state);
void unsized(numbers list);
void already_pointer(mat4 *m);
void unnamed(void (*call)(mat4 m), mat4);

typedef void (*on_matrix)(mat4 m, int count);

struct holder {
    void (*call)(mat4 m);
    mat4 matrix;
};
