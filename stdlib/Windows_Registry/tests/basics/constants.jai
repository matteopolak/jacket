// test: only(.WINDOWS)
// The registry constants of `Windows`, with the values `winreg.h` and `winnt.h` give them; a predefined key is a
// `LONG` sign-extended to a pointer, as in C.
W :: #import "Windows";

#assert OS == .WINDOWS;
#assert size_of(W.REGSAM) == 4 && size_of(W.LSTATUS) == 4;
#assert W.KEY_QUERY_VALUE == 1 && W.KEY_SET_VALUE == 2 && W.KEY_CREATE_SUB_KEY == 4;
#assert W.KEY_ENUMERATE_SUB_KEYS == 8 && W.KEY_NOTIFY == 16;
#assert W.KEY_WOW64_64KEY == 256 && W.KEY_WOW64_32KEY == 512;
#assert W.KEY_READ == 0x20019 && W.KEY_WRITE == 0x20006 && W.KEY_EXECUTE == W.KEY_READ;
#assert W.RRF_RT_REG_SZ == 2 && W.RRF_RT_REG_DWORD == 16;
#assert W.RRF_RT_DWORD == 24 && W.RRF_RT_QWORD == 72;
#assert type_of(W.HKEY_CURRENT_USER) == W.HKEY;
#assert cast(u64) W.HKEY_CLASSES_ROOT == 0xffffffff80000000;
#assert cast(u64) W.HKEY_CURRENT_USER == 0xffffffff80000001;
#assert cast(u64) W.HKEY_LOCAL_MACHINE == 0xffffffff80000002;
#assert cast(u64) W.HKEY_USERS == 0xffffffff80000003;
#assert cast(u64) W.HKEY_PERFORMANCE_DATA == 0xffffffff80000004;
#assert cast(u64) W.HKEY_CURRENT_CONFIG == 0xffffffff80000005;
#assert cast(u64) W.HKEY_DYN_DATA == 0xffffffff80000006;
#assert cast(u64) W.HKEY_CURRENT_USER_LOCAL_SETTINGS == 0xffffffff80000007;
#assert cast(u64) W.HKEY_PERFORMANCE_TEXT == 0xffffffff80000050;
#assert cast(u64) W.HKEY_PERFORMANCE_NLSTEXT == 0xffffffff80000060;

main :: () {}

//= exit 0
