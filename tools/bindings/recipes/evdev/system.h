// The types libevdev's headers take from the C library and the kernel's headers, for reading them on any machine.
// Nothing here is bound: `Linux` has the kernel's.
#pragma once

typedef __SIZE_TYPE__ size_t;
typedef __builtin_va_list va_list;

struct ff_effect;
struct input_absinfo;
struct input_event;
