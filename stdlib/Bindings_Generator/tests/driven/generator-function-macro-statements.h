typedef struct Stack Stack;
void rotate(Stack *stack, int index, int count);
void pop(Stack *stack, int count);
int push_text(Stack *stack, const char *text);

typedef struct Buffer { unsigned long count; char *bytes; Stack *stack; } Buffer;

#define REMOVE(stack, index) (rotate(stack, (index), -1), pop(stack, 1))
#define REMOVE_TWO(stack, index) (REMOVE(stack, index), REMOVE(stack, index))
#define POP_AND_COUNT(stack) (pop(stack, 1), (int) 4)
#define IGNORE_RESULT(stack, text) ((void) push_text(stack, text))
#define ADD_SIZE(buffer, amount) ((buffer)->count += (amount))
#define SET_COUNT(buffer, amount) (buffer)->count = (amount)
#define CLEAR(buffer) ((void) 0, SET_COUNT(buffer, 0), (buffer)->bytes = 0)

/* Left out. */
#define COUNT_OF(list) ((int) (sizeof(list) / sizeof((list)[0])))
#define PUSH_LITERAL(stack, text) push_text(stack, "" text)
#define NAME_OF(value) #value
#define USES_ASSIGNED(buffer) pop((buffer)->stack, (int) ((buffer)->count = 1))
#define USES_ADDED(buffer) pop((buffer)->stack, (int) ADD_SIZE(buffer, 1))
#define ASSIGN_ARGUMENT(value) ((value) = (int) 1)
#define ADD_ONE(buffer) ((buffer)->count++)
#define UNTYPED(value) (value)
#define CALLS_UNTYPED(value) UNTYPED((int) (value))
#define UNKNOWN(value) (((int) (value)) + missing_name)
