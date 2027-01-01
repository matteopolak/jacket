# Included by jacket's CMake project before Steam Audio's. Steam Audio looks for its dependencies as libraries its own
# script built: this builds them here from their pinned sources, and answers its `find_package` calls with them.
enable_language(C CXX)

# Its project asks for a universal build on a Mac, where jacket builds for one CPU.
set(JACKET_ARCHITECTURE "${CMAKE_OSX_ARCHITECTURES}")
if(APPLE AND NOT JACKET_ARCHITECTURE)
  set(JACKET_ARCHITECTURE "${CMAKE_HOST_SYSTEM_PROCESSOR}")
endif()

set(modules "${CMAKE_SOURCE_DIR}/build")
file(COPY "${JACKET_SOURCE}/core/build/SteamAudioHelpers.cmake" DESTINATION "${modules}")
foreach(found PFFFT MySOFA FlatBuffers)
  file(WRITE "${modules}/Find${found}.cmake" "set(${found}_FOUND TRUE)\n")
endforeach()

# zlib, under names no other zlib has: its `Z_PREFIX` names, which another recipe's copy has too, renamed once more.
file(STRINGS "${JACKET_SOURCE_zlib}/zconf.h" prefixed REGEX "define +[A-Za-z0-9_]+ +z_")
# Its table of error messages is the one name that `zconf.h` does not list.
set(renames "#define z_errmsg sa_z_errmsg\n")
foreach(line ${prefixed})
  # `#define name z_name`; the other lines that name a `z_` are types.
  if(line MATCHES "define +([A-Za-z0-9_]+) +z_([A-Za-z0-9_]+)" AND CMAKE_MATCH_1 STREQUAL CMAKE_MATCH_2)
    string(APPEND renames "#define z_${CMAKE_MATCH_1} sa_z_${CMAKE_MATCH_1}\n")
  endif()
endforeach()
file(WRITE "${CMAKE_BINARY_DIR}/sa_zlib_names.h" "${renames}")
# libmysofa only decompresses.
set(zlib_units adler32 crc32 inflate inffast inftrees zutil)
list(TRANSFORM zlib_units PREPEND "${JACKET_SOURCE_zlib}/")
list(TRANSFORM zlib_units APPEND ".c")
add_library(sa_zlib STATIC ${zlib_units})
target_include_directories(sa_zlib PUBLIC "${JACKET_SOURCE_zlib}")
target_compile_definitions(sa_zlib PUBLIC Z_PREFIX)
if(MSVC)
  target_compile_options(sa_zlib PUBLIC "/FI${CMAKE_BINARY_DIR}/sa_zlib_names.h")
else()
  target_compile_options(sa_zlib PUBLIC "SHELL:-include ${CMAKE_BINARY_DIR}/sa_zlib_names.h")
endif()

# libmysofa, which reads the SOFA files of custom HRTFs.
set(mysofa "${JACKET_SOURCE_libmysofa}/src")
set(CPACK_PACKAGE_VERSION_MAJOR 1)
set(CPACK_PACKAGE_VERSION_MINOR 3)
set(CPACK_PACKAGE_VERSION_PATCH 3)
configure_file("${mysofa}/config.h.in" "${CMAKE_BINARY_DIR}/mysofa/config.h")
file(WRITE "${CMAKE_BINARY_DIR}/mysofa/mysofa_export.h" "#define MYSOFA_EXPORT\n")
set(mysofa_units
  hrtf/reader hrtf/check hrtf/spherical hrtf/lookup hrtf/tools hrtf/kdtree hrtf/neighbors hrtf/interpolate
  hrtf/resample hrtf/loudness hrtf/minphase hrtf/easy hrtf/cache resampler/speex_resampler
  hdf/superblock hdf/dataobject hdf/btree hdf/fractalhead hdf/gunzip hdf/gcol)
list(TRANSFORM mysofa_units PREPEND "${mysofa}/")
list(TRANSFORM mysofa_units APPEND ".c")
add_library(sa_mysofa STATIC ${mysofa_units})
target_include_directories(sa_mysofa PUBLIC "${mysofa}/hrtf" "${CMAKE_BINARY_DIR}/mysofa")
target_link_libraries(sa_mysofa PRIVATE sa_zlib)
add_library(MySOFA::MySOFA ALIAS sa_mysofa)

add_library(sa_pffft STATIC "${JACKET_SOURCE_pffft}/pffft.c" "${JACKET_SOURCE_pffft}/pffft_common.c")
target_include_directories(sa_pffft PUBLIC "${JACKET_SOURCE_pffft}")
target_compile_definitions(sa_pffft PRIVATE _USE_MATH_DEFINES)
add_library(PFFFT::PFFFT ALIAS sa_pffft)

# The FlatBuffers compiler, which the build runs over Steam Audio's schemas, and its headers.
set(FLATBUFFERS_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(FLATBUFFERS_BUILD_FLATLIB OFF CACHE BOOL "" FORCE)
set(FLATBUFFERS_BUILD_FLATHASH OFF CACHE BOOL "" FORCE)
set(FLATBUFFERS_INSTALL OFF CACHE BOOL "" FORCE)
add_subdirectory("${JACKET_SOURCE_flatbuffers}" flatbuffers EXCLUDE_FROM_ALL)
# Its warnings are errors, and newer compilers have more of them.
if(NOT MSVC)
  target_compile_options(flatc PRIVATE -Wno-error)
endif()
set(FlatBuffers_EXECUTABLE flatc)
add_library(sa_flatbuffers INTERFACE)
target_include_directories(sa_flatbuffers INTERFACE "${JACKET_SOURCE_flatbuffers}/include")
add_library(FlatBuffers::FlatBuffers ALIAS sa_flatbuffers)
