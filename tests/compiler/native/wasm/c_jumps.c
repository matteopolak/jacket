/* setjmp and longjmp in C code linked into a wasm program, compiled with
   `-mexception-handling -mllvm -wasm-enable-sjlj` and tools/native_libs/wasm/sjlj.c: each line is
   one check. */
typedef unsigned long long jmp_buf[8];
int setjmp(jmp_buf env);
_Noreturn void longjmp(jmp_buf env, int value);

static int depth_reached;

static void descend(jmp_buf *env, int depth, int value) {
    depth_reached = depth;
    if (depth == 0) longjmp(*env, value);
    descend(env, depth - 1, value);
}

/* setjmp returns 0, then what longjmp passed from `depth` calls below. */
static int jump_from(int depth, int value) {
    jmp_buf env;
    int result = setjmp(env);
    if (result == 0) {
        descend(&env, depth, value);
        return -1;
    }
    return result;
}

/* A function with an env of its own between the jump and its target passes the jump on. */
static int inner_calls;

static void middle(jmp_buf *outer) {
    jmp_buf own;
    if (setjmp(own)) {
        inner_calls = -100; /* never: the jump is for the outer env */
        return;
    }
    inner_calls += 1;
    longjmp(*outer, 7);
}

static int through_another_env(void) {
    jmp_buf outer;
    int result = setjmp(outer);
    if (result == 0) {
        middle(&outer);
        return -1;
    }
    return result;
}

/* The same env, jumped to again: setjmp returns once per longjmp. */
static int count_returns(void) {
    jmp_buf env;
    volatile int returns = 0;
    int result = setjmp(env);
    returns += 1;
    if (result < 3) longjmp(env, result + 1);
    return returns;
}

/* How many of the checks failed; `first` gets the number of the first that did. */
int c_jumps_failures(int *first) {
    int failures = 0;
    int n = 0;
#define CHECK(condition) do { n += 1; if (!(condition)) { if (!failures) *first = n; failures += 1; } } while (0)

    CHECK(jump_from(0, 5) == 5);
    CHECK(jump_from(20, 9) == 9);
    CHECK(depth_reached == 0);
    CHECK(jump_from(3, 0) == 1); /* longjmp(env, 0) makes setjmp return 1 */
    CHECK(through_another_env() == 7);
    CHECK(inner_calls == 1);
    CHECK(count_returns() == 4);
    return failures;
}
