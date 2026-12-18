// setjmp and longjmp for C code compiled to WebAssembly with `-mllvm -wasm-enable-sjlj`.
//
// Clang lowers each `setjmp(env)` into a call to `__wasm_setjmp(env, label, id)`, where `label`
// names the setjmp call site (never 0) and `id` is unique to the running call of the function
// that holds it. `longjmp(env, val)` becomes `__wasm_longjmp(env, val)`, which throws a WebAssembly
// exception tagged `__c_longjmp` carrying the address of an `{env, val}` pair. Every function that
// calls setjmp catches that exception and asks `__wasm_setjmp_test(env, id)` which of its labels
// the env was saved at: a label resumes there with `val`, and 0 (an env saved by another function
// or another call of this one) rethrows it to the callers.
//
// An env therefore holds the id and label of its setjmp and the pair longjmp throws: four words.
// A `jmp_buf` of at least that size works; tools/native_libs/wasm/ftstdlib.h declares eight.

typedef __SIZE_TYPE__ size_t;

struct jump_target {
    void *invocation;  // the `id` of the call that saved the env
    unsigned label;    // the setjmp call site within it, never 0
};

struct thrown_jump {
    void *env;  // the env longjmp was given
    int value;  // what setjmp returns there, never 0
};

struct jump_buffer {
    struct jump_target target;
    struct thrown_jump thrown;
};

// The tag of the exception `__wasm_longjmp` throws: one pointer, the `struct thrown_jump`.
// Clang only references it, so the program has to define it once.
#if __wasm64__
__asm__(".globl __c_longjmp\n.tagtype __c_longjmp i64\n__c_longjmp:\n");
#else
__asm__(".globl __c_longjmp\n.tagtype __c_longjmp i32\n__c_longjmp:\n");
#endif

/// Records in `env` the setjmp call site `label` of the function call `invocation`.
void __wasm_setjmp(void *env, unsigned label, void *invocation) {
    struct jump_buffer *buffer = env;
    buffer->target.invocation = invocation;
    buffer->target.label = label;
}

/// The label `env` was saved at if `invocation` saved it, else 0.
unsigned __wasm_setjmp_test(void *env, void *invocation) {
    struct jump_buffer *buffer = env;
    return buffer->target.invocation == invocation ? buffer->target.label : 0;
}

/// Unwinds to the setjmp that saved `env`, which then returns `value` (1 if `value` is 0, as C
/// requires of longjmp).
_Noreturn void __wasm_longjmp(void *env, int value) {
    struct jump_buffer *buffer = env;
    buffer->thrown.env = env;
    buffer->thrown.value = value ? value : 1;
    __builtin_wasm_throw(1, &buffer->thrown);
}
