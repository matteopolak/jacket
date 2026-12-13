typedef enum Mode { MODE_A, MODE_B } Mode;
typedef struct Vec { float x, y; } Vec;
typedef int Flags;
typedef struct Holder {
    Mode Mode;
    Flags Flags;
    char Vec[4];
    Vec other;
    struct Inner { int x; } Inner;
} Holder;
