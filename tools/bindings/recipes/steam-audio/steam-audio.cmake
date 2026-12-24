# Included by jacket's CMake project after Steam Audio's own, with JACKET_SOURCE naming its core
# folder. Its `phonon` target is static here. This puts the code of the dependencies into it and
# adds the shared library from the same object files.
enable_language(CXX)

# The part of zlib that reads the compressed blocks of a SOFA file, under names of its own, so that
# a program can link another library's copy too.
set(zlib_sources)
foreach(name adler32 crc32 inffast inflate inftrees zutil)
  list(APPEND zlib_sources "${JACKET_SOURCE_zlib}/${name}.c")
endforeach()
set(zlib_names)
foreach(name
    adler32 adler32_z adler32_combine adler32_combine64 crc32 crc32_z crc32_combine crc32_combine64
    crc32_combine_gen crc32_combine_gen64 crc32_combine_op get_crc_table inflate inflateCodesUsed
    inflateCopy inflateEnd inflateGetDictionary inflateGetHeader inflateInit_ inflateInit2_
    inflateMark inflatePrime inflateReset inflateReset2 inflateResetKeep inflateSetDictionary
    inflateSync inflateSyncPoint inflateUndermine inflateValidate inflate_copyright inflate_fast
    inflate_table zcalloc zcfree zError zlibCompileFlags zlibVersion z_errmsg)
  list(APPEND zlib_names "${name}=ipl_z_${name}")
endforeach()

set(mysofa_sources)
foreach(name
    hrtf/reader hrtf/check hrtf/spherical hrtf/lookup hrtf/tools hrtf/kdtree hrtf/neighbors
    hrtf/interpolate hrtf/resample hrtf/loudness hrtf/minphase hrtf/easy hrtf/cache
    hdf/superblock hdf/dataobject hdf/btree hdf/fractalhead hdf/gunzip hdf/gcol
    resampler/speex_resampler)
  list(APPEND mysofa_sources "${JACKET_SOURCE_libmysofa}/src/${name}.c")
endforeach()

# Single precision only, which is all Steam Audio calls.
add_library(jacket_phonon_deps OBJECT
  "${JACKET_SOURCE_pffft}/pffft.c"
  "${JACKET_SOURCE_pffft}/pffft_common.c"
  ${mysofa_sources}
  ${zlib_sources})
target_link_libraries(jacket_phonon_deps PRIVATE PFFFT::PFFFT MySOFA::MySOFA)
target_include_directories(jacket_phonon_deps PRIVATE "${JACKET_SOURCE_zlib}")
target_compile_definitions(jacket_phonon_deps PRIVATE
  ${zlib_names} _USE_MATH_DEFINES PFFFT_SCALVEC_ENABLED=1)
set_target_properties(jacket_phonon_deps PROPERTIES C_STANDARD 99 C_VISIBILITY_PRESET hidden)
if(MSVC)
  target_compile_definitions(jacket_phonon_deps PRIVATE _CRT_SECURE_NO_WARNINGS)
else()
  # pffft uses NEON on Arm only with this.
  target_compile_definitions(jacket_phonon_deps PRIVATE PFFFT_ENABLE_NEON=1)
endif()

target_link_libraries(phonon PRIVATE jacket_phonon_deps)

add_library(jacket_phonon_shared SHARED "${JACKET_SOURCE}/src/core/pch.cpp")
target_link_libraries(jacket_phonon_shared PRIVATE core hrtf jacket_phonon_deps)
target_compile_definitions(jacket_phonon_shared PRIVATE STEAMAUDIO_BUILDING_CORE)
set_target_properties(jacket_phonon_shared PROPERTIES
  CXX_STANDARD 14 DISABLE_PRECOMPILE_HEADERS ON)

if(UNIX)
  target_link_libraries(jacket_phonon_deps PUBLIC m)
endif()

# jacket has the static library name no C runtime (`/Zl`), and its objects are not those of the
# `phonon` target. The DLL gets the runtime's name from pch.cpp.
if(MSVC)
  foreach(target core hrtf jacket_phonon_deps)
    target_compile_options(${target} PRIVATE /Zl)
  endforeach()
endif()

# The macOS plugin bundle is for game engines.
if(TARGET phonon_bundle)
  set_target_properties(phonon_bundle PROPERTIES EXCLUDE_FROM_ALL TRUE)
endif()
