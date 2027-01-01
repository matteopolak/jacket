# Included by jacket's CMake project before GameNetworkingSockets'. Its messages are Protocol Buffers: the library and
# its compiler are built here from their pinned source, and answer its `find_package(Protobuf)`.
enable_language(C CXX)

# Windows has its own cryptography; elsewhere the system's OpenSSL does it.
if(WIN32)
  set(USE_CRYPTO BCrypt CACHE STRING "" FORCE)
endif()

# It is a static library, which GameNetworkingSockets has to be told on Windows.
set(Protobuf_USE_STATIC_LIBS ON CACHE BOOL "" FORCE)
set(protobuf_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(protobuf_BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(protobuf_WITH_ZLIB OFF CACHE BOOL "" FORCE)
set(protobuf_INSTALL OFF CACHE BOOL "" FORCE)
add_subdirectory("${JACKET_SOURCE_protobuf}" protobuf EXCLUDE_FROM_ALL)

file(WRITE "${CMAKE_BINARY_DIR}/found/ProtobufConfig.cmake" [==[
set(Protobuf_FOUND TRUE)
function(protobuf_generate_cpp sources headers)
  set(includes)
  foreach(proto ${ARGN})
    get_filename_component(file "${proto}" ABSOLUTE)
    get_filename_component(folder "${file}" DIRECTORY)
    list(APPEND includes "-I${folder}")
  endforeach()
  list(REMOVE_DUPLICATES includes)
  set(written_sources)
  set(written_headers)
  foreach(proto ${ARGN})
    get_filename_component(file "${proto}" ABSOLUTE)
    get_filename_component(name "${file}" NAME_WE)
    set(source "${CMAKE_CURRENT_BINARY_DIR}/${name}.pb.cc")
    set(header "${CMAKE_CURRENT_BINARY_DIR}/${name}.pb.h")
    add_custom_command(OUTPUT "${source}" "${header}"
      COMMAND protoc ${includes} "--cpp_out=${CMAKE_CURRENT_BINARY_DIR}" "${file}"
      DEPENDS protoc "${file}" VERBATIM)
    list(APPEND written_sources "${source}")
    list(APPEND written_headers "${header}")
  endforeach()
  set(${sources} ${written_sources} PARENT_SCOPE)
  set(${headers} ${written_headers} PARENT_SCOPE)
endfunction()
]==])
set(Protobuf_DIR "${CMAKE_BINARY_DIR}/found" CACHE PATH "" FORCE)
