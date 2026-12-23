typedef struct __attribute__((aligned(16))) Whole { long long low, high; } Whole;
typedef struct Member { _Alignas(16) long long low; long long high; } Member;
typedef struct Pair { long long low, high; } Pair;
typedef struct __attribute__((aligned(8))) Words { int low, high; } Words;
typedef struct __attribute__((aligned(16))) Large { long long values[4]; } Large;
typedef struct __attribute__((aligned(16))) Holder { Whole whole; } Holder;

void take_whole(int first, Whole value);
void take_member(int first, Member value);
void take_pair(int first, Pair value);
void take_words(int first, Words value);
void take_large(int first, Large value);
void take_holder(int first, Holder value);
void take_pointer(int first, Whole *value);
Whole make_whole(void);
typedef void (*On_Whole)(Whole value);
void set_handler(void (*handler)(int first, Whole value));
typedef struct Table { void (*visit)(Words value); } Table;
