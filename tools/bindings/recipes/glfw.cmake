# Included by jacket's CMake project after GLFW's own, with JACKET_SOURCE naming GLFW's source.
# GLFW builds one library, static or shared; this adds the shared one from the same sources.
# SDL compiles this Wayland protocol too: GLFW's copy has a name of its own, so a program can link both.
target_compile_definitions(glfw PRIVATE
  wp_fractional_scale_manager_v1_interface=glfw_wp_fractional_scale_manager_v1_interface)

get_target_property(glfw_sources glfw SOURCES)
set(compiled)
foreach(source IN LISTS glfw_sources)
  # The headers, the generated Wayland ones among them, are only included.
  if(source MATCHES "\\.[cm]$")
    if(NOT IS_ABSOLUTE "${source}")
      set(source "${JACKET_SOURCE}/src/${source}")
    endif()
    list(APPEND compiled "${source}")
  endif()
endforeach()

# GLFW links to it, and an imported target is seen only where it was found.
find_package(Threads REQUIRED)
add_library(jacket_glfw_shared SHARED ${compiled})
add_dependencies(jacket_glfw_shared glfw)
foreach(property INCLUDE_DIRECTORIES COMPILE_DEFINITIONS COMPILE_OPTIONS LINK_LIBRARIES C_STANDARD C_EXTENSIONS)
  get_target_property(value glfw ${property})
  if(value)
    set_target_properties(jacket_glfw_shared PROPERTIES ${property} "${value}")
  endif()
endforeach()
target_compile_definitions(jacket_glfw_shared PRIVATE _GLFW_BUILD_DLL)
if(UNIX)
  target_compile_options(jacket_glfw_shared PRIVATE -fvisibility=hidden)
endif()
