# Included by jacket's CMake project after Steam Audio's. The static library holds the libraries it is built with, and
# the shared one is linked from all of it.
foreach(bundled sa_zlib sa_mysofa sa_pffft)
  target_sources(phonon PRIVATE $<TARGET_OBJECTS:${bundled}>)
endforeach()

# It asks for an old C++ ABI when AVX is on, which the C++ library of current compilers does not compile with.
foreach(built core hrtf phonon)
  get_target_property(options ${built} COMPILE_OPTIONS)
  list(REMOVE_ITEM options -fabi-version=6)
  set_target_properties(${built} PROPERTIES COMPILE_OPTIONS "${options}")
endforeach()

if(APPLE)
  set_target_properties(core hrtf phonon PROPERTIES OSX_ARCHITECTURES "${JACKET_ARCHITECTURE}")
endif()

if(MSVC)
  # Link-time code generation leaves objects that only Microsoft's own linker reads.
  foreach(built core hrtf phonon)
    target_compile_options(${built} PRIVATE /GL-)
  endforeach()
endif()

file(WRITE "${CMAKE_BINARY_DIR}/jacket_phonon.cpp" "")
add_library(jacket_phonon_shared SHARED "${CMAKE_BINARY_DIR}/jacket_phonon.cpp")
add_dependencies(jacket_phonon_shared phonon)
if(APPLE)
  target_link_options(jacket_phonon_shared PRIVATE -Wl,-force_load $<TARGET_FILE:phonon>)
elseif(MSVC)
  # The static library holds the version resource, which the linker refuses to have beside its own manifest.
  target_link_options(jacket_phonon_shared PRIVATE /WHOLEARCHIVE:$<TARGET_FILE:phonon> /MANIFEST:NO)
else()
  target_link_options(jacket_phonon_shared PRIVATE -Wl,--whole-archive $<TARGET_FILE:phonon> -Wl,--no-whole-archive)
  target_link_libraries(jacket_phonon_shared PRIVATE pthread m)
endif()
