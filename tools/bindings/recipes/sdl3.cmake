# Included by jacket's CMake project after SDL's own, with JACKET_SOURCE naming SDL's source.
if(MSVC)
  # An inline helper that is not there must fail the compile, not become an assumed `int`
  # function that fails at the DLL's link.
  target_compile_options(SDL3-static PRIVATE /we4013)
  target_compile_options(SDL3-shared PRIVATE /we4013)
endif()

# The shared library of a Linux build exports only what SDL's version script names; the
# `JAI_SDL3_` wrappers are added to a copy of it.
if(UNIX AND NOT APPLE)
  file(READ "${JACKET_SOURCE}/src/dynapi/SDL_dynapi.sym" symbols)
  string(REPLACE "# extra symbols go here" "JAI_SDL3_*; # extra symbols go here" symbols "${symbols}")
  file(WRITE "${CMAKE_BINARY_DIR}/jacket.sym" "${symbols}")
  get_target_property(link_options SDL3-shared LINK_OPTIONS)
  string(REPLACE "${JACKET_SOURCE}/src/dynapi/SDL_dynapi.sym" "${CMAKE_BINARY_DIR}/jacket.sym" link_options "${link_options}")
  set_property(TARGET SDL3-shared PROPERTY LINK_OPTIONS "${link_options}")
endif()
