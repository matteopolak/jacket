# Included by jacket's CMake project after GameNetworkingSockets'. The static library holds the Protocol Buffers it is
# built with.
target_sources(GameNetworkingSockets_s PRIVATE $<TARGET_OBJECTS:libprotobuf>)
