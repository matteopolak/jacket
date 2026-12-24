// The types dxcapi.h takes from `windows.h` and `unknwn.h`, for reading it on any machine. Nothing here is bound:
// `Windows` has them.
#pragma once

#define _WIN32_WINNT 0x0A00
#define CP_ACP 0

#define STDMETHODCALLTYPE __stdcall
#define DECLSPEC_NOVTABLE __declspec(novtable)

// What a caller may pass, for tools that check programs.
#define _In_
#define _In_z_
#define _In_opt_
#define _In_opt_z_
#define _In_bytecount_(size)
#define _In_reads_(size)
#define _In_opt_count_(size)
#define _In_count_(size)
#define _In_reads_opt_(size)
#define _In_z_count_(size)
#define _Out_
#define _Out_opt_
#define _Outptr_
#define _Outptr_result_z_
#define _Outptr_opt_result_z_
#define _Outptr_result_maybenull_
#define _Outptr_result_nullonfailure_
#define _COM_Outptr_
#define _COM_Outptr_opt_
#define _COM_Outptr_result_maybenull_
#define _COM_Outptr_opt_result_maybenull_
#define _Inout_
#define _Inout_opt_
#define _Maybenull_
#define _Null_terminated_

typedef int BOOL;
typedef unsigned char BYTE;
typedef unsigned char UINT8;
typedef unsigned int UINT;
typedef unsigned int UINT32;
typedef unsigned long long UINT64;
typedef unsigned long ULONG;
typedef long HRESULT;
typedef decltype(sizeof(0)) SIZE_T;
typedef void *LPVOID;
typedef const void *LPCVOID;
typedef const char *LPCSTR;
typedef wchar_t WCHAR;
typedef wchar_t *LPWSTR;
typedef const wchar_t *LPCWSTR;
typedef wchar_t *BSTR;

typedef struct _GUID
{
    unsigned long Data1;
    unsigned short Data2;
    unsigned short Data3;
    unsigned char Data4[8];
} GUID;

typedef GUID IID;
typedef GUID CLSID;

// Macros in the system's headers too.
#define REFIID const IID &
#define REFCLSID const CLSID &

struct IMalloc;
struct IStream;

struct __declspec(uuid("00000000-0000-0000-C000-000000000046")) IUnknown
{
    virtual HRESULT STDMETHODCALLTYPE QueryInterface(REFIID riid, void **ppvObject) = 0;
    virtual ULONG STDMETHODCALLTYPE AddRef() = 0;
    virtual ULONG STDMETHODCALLTYPE Release() = 0;
};
