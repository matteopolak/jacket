# Included by jacket's CMake project after Assimp's own, with JACKET_SOURCE naming Assimp's source.
# Assimp builds one library, static or shared; this links the shared one from the static one's object
# files, so the source is compiled once, and puts its zlib into both, under names of its own.
if(CMAKE_VERSION VERSION_LESS 3.21)
  message(FATAL_ERROR "the assimp recipe needs CMake 3.21 or newer")
endif()

# The wrapper project knows only C; the library is C++.
enable_language(CXX)

file(GLOB zlib_sources "${JACKET_SOURCE}/contrib/zlib/*.c")
target_sources(assimp PRIVATE ${zlib_sources})
# ASSIMP_BUILD_DLL_EXPORT turns on the export marks of the API, which the DLL needs.
target_compile_definitions(assimp PRIVATE Z_PREFIX ASSIMP_BUILD_DLL_EXPORT)
if(MSVC)
  target_compile_options(assimp PRIVATE /bigobj /EHsc)
endif()

add_library(jacket_assimp_shared SHARED $<TARGET_OBJECTS:assimp>)
set_target_properties(jacket_assimp_shared PROPERTIES LINKER_LANGUAGE CXX)
if(WIN32)
  # jacket has the objects name no C runtime (`/Zl`), so the DLL links the static one by name.
  target_link_libraries(jacket_assimp_shared PRIVATE advapi32 libcmt libcpmt libvcruntime libucrt)
endif()
