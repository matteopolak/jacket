# Included by jacket's CMake project after Assimp's own. Assimp builds one library, static or shared: this has the
# static one hold its copy of zlib, under names no other zlib has, and links the shared one from all of it.
target_compile_definitions(assimp PRIVATE Z_PREFIX)
target_compile_definitions(zlibstatic PRIVATE Z_PREFIX)
target_sources(assimp PRIVATE $<TARGET_OBJECTS:zlibstatic>)
# This zlib takes today's macOS for the one before it had `fdopen`, and defines the name away unless it is defined.
if(APPLE)
  target_compile_definitions(zlibstatic PRIVATE fdopen=fdopen)
endif()

# A DLL exports only what is marked. Every file includes the marks, so the static library is built with them on.
if(WIN32)
  target_compile_definitions(assimp PRIVATE ASSIMP_BUILD_DLL_EXPORT)
endif()

enable_language(CXX)
file(WRITE "${CMAKE_BINARY_DIR}/jacket_assimp.cpp" "")
add_library(jacket_assimp_shared SHARED "${CMAKE_BINARY_DIR}/jacket_assimp.cpp")
add_dependencies(jacket_assimp_shared assimp)
if(APPLE)
  target_link_options(jacket_assimp_shared PRIVATE -Wl,-force_load $<TARGET_FILE:assimp>)
elseif(MSVC)
  # The static library holds a resource file, and the linker takes only one, so it adds no manifest of its own.
  target_link_options(jacket_assimp_shared PRIVATE /WHOLEARCHIVE:$<TARGET_FILE:assimp> /MANIFEST:NO)
else()
  target_link_options(jacket_assimp_shared PRIVATE -Wl,--whole-archive $<TARGET_FILE:assimp> -Wl,--no-whole-archive)
endif()
