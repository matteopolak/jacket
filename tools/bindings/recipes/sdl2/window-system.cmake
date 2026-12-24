# Included by jacket's CMake project after SDL's own, with JACKET_SOURCE naming SDL's source.
# Without the files of a window system, SDL's checks leave it out and build a library that opens no window.
if(UNIX AND NOT APPLE)
  get_directory_property(x11 DIRECTORY "${JACKET_SOURCE}" DEFINITION HAVE_X11)
  get_directory_property(wayland DIRECTORY "${JACKET_SOURCE}" DEFINITION HAVE_WAYLAND)
  if(NOT x11 AND NOT wayland)
    message(FATAL_ERROR "SDL2 found the development files of neither X11 nor Wayland. Install them: `apt install libxext-dev` (Debian, Ubuntu), `dnf install libXext-devel` (Fedora) or `pacman -S libxext` (Arch); https://wiki.libsdl.org/SDL2/README/linux lists what SDL can use")
  endif()
endif()
