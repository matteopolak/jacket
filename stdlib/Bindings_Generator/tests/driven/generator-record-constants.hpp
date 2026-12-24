typedef struct _GUID {
    unsigned long Data1;
    unsigned short Data2;
    unsigned short Data3;
    unsigned char Data4[8];
} GUID;

typedef GUID CLSID;

typedef struct Color { unsigned char red, green, blue, context; } Color;
typedef struct Border { Color color; float width; int dash[4]; } Border;

const CLSID CLSID_Compiler = { 0x73e22d93, 0xe6ce, 0x47f3, { 0xb5, 0xbf, 0xf0, 0x66, 0x4f, 0x39, 0xc1, 0xb0 } };
const GUID CLSID_Newest = CLSID_Compiler;

static const Color Opaque = { .blue = 7, .context = 1 + 2 };
static const Border Thin = { { 1, 2, 3, 4 }, 0.5f, { 6, 8 } };
