// The functions of the X11 clipboard library (x11.c), which `Clipboard` calls
// through the bindings generated from this header. `parent` is the X11 window
// that asks, or 0 for none.
#ifndef PORTABLE_CLIPBOARD_H
#define PORTABLE_CLIPBOARD_H
#include <stddef.h>
#include <stdint.h>

// The X11 `Window` (`XID`) and `size_t`, under names of their own: both are as
// wide as a pointer.
typedef unsigned long portable_clipboard_window;
typedef size_t portable_clipboard_size;

int portable_clipboard_text(portable_clipboard_window parent,
                            const unsigned char *text,
                            portable_clipboard_size size);
int portable_clipboard_bitmap(portable_clipboard_window parent, int32_t width,
                              int32_t height, const unsigned char *pixels,
                              int32_t channels, int flip);
// Gives the clipboard's text in a buffer that `portable_clipboard_free`
// releases.
int portable_clipboard_read(portable_clipboard_window parent,
                            unsigned char **text,
                            portable_clipboard_size *size);
void portable_clipboard_free(void *text);
#endif
