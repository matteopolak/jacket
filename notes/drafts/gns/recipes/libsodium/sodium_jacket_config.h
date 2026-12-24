/* What libsodium's `configure` finds, for the compilers jacket uses. It is included before every unit
   and before the headers the generator reads. A recipe's defines cannot differ between CPUs, so the
   choices of an instruction set are made here. Microsoft's compiler gets the x64 and Arm ones from
   libsodium's own `private/common.h`. */
#ifndef SODIUM_JACKET_CONFIG_H
#define SODIUM_JACKET_CONFIG_H

#define CONFIGURED 1
#define NATIVE_LITTLE_ENDIAN 1

#if defined(__GNUC__)
#define HAVE_ATOMIC_OPS 1
#define HAVE_C11_MEMORY_FENCES 1
#define HAVE_GCC_MEMORY_FENCES 1
#define HAVE_INLINE_ASM 1
#define HAVE_INTTYPES_H 1
#define HAVE_STDINT_H 1
#ifdef __SIZEOF_INT128__
#define HAVE_TI_MODE 1
#endif

#if defined(__x86_64__)
#define HAVE_CPUID 1
#define HAVE_MMINTRIN_H 1
#define HAVE_EMMINTRIN_H 1
#define HAVE_PMMINTRIN_H 1
#define HAVE_TMMINTRIN_H 1
#define HAVE_SMMINTRIN_H 1
#define HAVE_AVXINTRIN_H 1
#define HAVE_AVX2INTRIN_H 1
#define HAVE_AVX512FINTRIN_H 1
#define HAVE_WMMINTRIN_H 1
#define HAVE_RDRAND 1
#elif defined(__aarch64__)
#define HAVE_ARMCRYPTO 1
#endif
#endif

#endif
