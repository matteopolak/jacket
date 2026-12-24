typedef int level_storage;
typedef signed char small;
typedef small byte_storage;
typedef unsigned word_storage;

enum Level : level_storage { LEVEL_LOW = -1, LEVEL_HIGH = 2 };
enum Byte : byte_storage { BYTE_LOW = -128 };
enum Word : word_storage { WORD_HIGH = 0xffffffff };
