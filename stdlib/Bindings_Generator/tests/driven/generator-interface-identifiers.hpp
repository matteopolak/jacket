#define INTERFACE(name, identifier) struct __declspec(uuid(identifier)) name

typedef struct _GUID {
    unsigned long Data1;
    unsigned short Data2;
    unsigned short Data3;
    unsigned char Data4[8];
} GUID;

INTERFACE(IBlob, "8BA5FB08-5195-40e2-AC58-0D989C3A0102");
struct IBlob { virtual int Size() = 0; };

struct __declspec(uuid("00000000-0000-0000-C000-000000000046")) IBase { virtual int AddRef() = 0; };
struct Plain { int value; };
