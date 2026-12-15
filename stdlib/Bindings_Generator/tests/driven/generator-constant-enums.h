#include <stdint.h>

typedef uint64_t Flags;
typedef Flags Usage;
static const Usage Usage_None = 0x0000000000000000;
static const Usage Usage_Read = 0x0000000000000001;
static const Usage Usage_Write = 0x0000000000000002;
static const Usage Usage_Exec = 0x0000000000000004;

typedef uint32_t Kind;
static const Kind Kind_Red = 1;
static const Kind Kind_Green = 2;
static const Kind Kind_Blue = 3;

typedef uint32_t Handle;
