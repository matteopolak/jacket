/* Read before the headers of a Direct3D 12 module so that its COM methods that return a struct are
 * declared by value, as `D3D12_CPU_DESCRIPTOR_HANDLE GetCPUDescriptorHandleForHeapStart()`.
 *
 * MinGW-w64 declares each such method twice: with a trailing `__ret` pointer when
 * WIDL_EXPLICIT_AGGREGATE_RETURNS is defined, which it does for every C++ compiler that says it is GCC,
 * and by value otherwise. The pointer form works around MinGW's own struct-return rules, which differ
 * from Microsoft's. The by-value form is what the method is: Microsoft's C++ ABI passes the pointer to
 * the result after `this`, and jaic does the same for a `#cpp_method` that returns a struct. */
#include <_mingw.h>
#undef WIDL_EXPLICIT_AGGREGATE_RETURNS
