// The function-like macros that the native modules bind, with just enough of each library's types to give them theirs.

// freetype
typedef struct FT_FaceRec_ { long face_flags; } FT_FaceRec, *FT_Face;
#define FT_FACE_FLAG_KERNING ( 1L << 6 )
#define FT_HAS_KERNING( face ) \
          ( !!( (face)->face_flags & FT_FACE_FLAG_KERNING ) )

// SDL
typedef struct SDL_version { unsigned char major; unsigned char minor; } SDL_version;
typedef struct SDL_RWops SDL_RWops;
typedef struct SDL_Surface SDL_Surface;
SDL_RWops *SDL_RWFromFile(const char *file, const char *mode);
SDL_Surface *SDL_LoadBMP_RW(SDL_RWops *src, int freesrc);
#define SDL_MAJOR_VERSION 2
#define SDL_MINOR_VERSION 0
#define SDL_BUTTON(X)       (1 << ((X)-1))
#define SDL_VERSION(x)                          \
{                                               \
    (x)->major = SDL_MAJOR_VERSION;             \
    (x)->minor = SDL_MINOR_VERSION;             \
}
#define SDL_LoadBMP(file)   SDL_LoadBMP_RW(SDL_RWFromFile(file, "rb"), 1)

// X11
typedef unsigned long XID;
typedef XID Window;
typedef struct _XGC *GC;
typedef struct Visual Visual;
typedef struct { Window root; GC default_gc; Visual *root_visual; unsigned long white_pixel; unsigned long black_pixel; } Screen;
typedef struct _XDisplay Display;
typedef struct { int fd; int default_screen; Screen *screens; } *_XPrivDisplay;
typedef struct _XImage { struct funcs { int (*destroy_image)(struct _XImage *); } f; } XImage;
#define DefaultScreen(dpy) 	(((_XPrivDisplay)(dpy))->default_screen)
#define ScreenOfDisplay(dpy, scr)(&((_XPrivDisplay)(dpy))->screens[scr])
#define DefaultRootWindow(dpy) 	(ScreenOfDisplay(dpy,DefaultScreen(dpy))->root)
#define DefaultScreenOfDisplay(dpy) ScreenOfDisplay(dpy,DefaultScreen(dpy))
#define DefaultGC(dpy, scr) 	(ScreenOfDisplay(dpy,scr)->default_gc)
#define DefaultVisual(dpy, scr) (ScreenOfDisplay(dpy,scr)->root_visual)
#define BlackPixel(dpy, scr) 	(ScreenOfDisplay(dpy,scr)->black_pixel)
#define WhitePixel(dpy, scr) 	(ScreenOfDisplay(dpy,scr)->white_pixel)
#define XDestroyImage(ximage) \
	((*((ximage)->f.destroy_image))((ximage)))
