#include <stddef.h>

static const char ZERO_INSIDE[] = "a\0b";
static const char ESCAPES[] = "\x01"
                              "f\"\\\n?";
static const char NO_ZERO[2] = "hi";
static const signed char SIGNED[] = "\xff";
static const wchar_t WIDE[] = L"a";
static const wchar_t FILLED[8] = L"\u00e9\u20ac7\0x";
static const __CHAR16_TYPE__ SURROGATES[] = u"\U0001F600z";
