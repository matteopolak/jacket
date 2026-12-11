# TPDE's LLVM back end and the C entry point jaic calls (src/shim.cpp), and the compiler for the
# flat jaic IR (src/jai), as static libraries.
# build.rs configures this with LLVM_DIR and TPDE_CLANG from the LLVM that jaic links.
cmake_minimum_required(VERSION 3.22)
project(jaic_tpde C CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)
set(CMAKE_C_VISIBILITY_PRESET hidden)
set(CMAKE_CXX_VISIBILITY_PRESET hidden)
set(CMAKE_VISIBILITY_INLINES_HIDDEN ON)
set(CMAKE_ARCHIVE_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR}/lib)

find_package(LLVM REQUIRED CONFIG)
find_package(Python3 3.10 REQUIRED COMPONENTS Interpreter)

if (NOT TPDE_CLANG)
    message(FATAL_ERROR "TPDE_CLANG must name the Clang of the LLVM at ${LLVM_DIR}")
endif ()

set(VENDOR ${CMAKE_CURRENT_SOURCE_DIR}/vendor)
set(GENERATED ${CMAKE_CURRENT_BINARY_DIR}/generated)
file(MAKE_DIRECTORY ${GENERATED})

add_compile_options($<$<COMPILE_LANGUAGE:CXX>:-fno-exceptions>)
add_compile_definitions(TPDE_ARCH_X86_64 TPDE_ARCH_AARCH64)
separate_arguments(LLVM_DEFINITIONS_LIST NATIVE_COMMAND ${LLVM_DEFINITIONS})

# fadec: the x86-64 encoder, its tables generated from instrs.txt.
set(FADEC ${VENDOR}/deps/fadec)
add_custom_command(
    OUTPUT ${GENERATED}/fadec-encode2-public.inc ${GENERATED}/fadec-encode2-private.inc
    COMMAND Python3::Interpreter ${FADEC}/parseinstrs.py encode2 ${FADEC}/instrs.txt
        ${GENERATED}/fadec-encode2-public.inc ${GENERATED}/fadec-encode2-private.inc --32 --64
    DEPENDS ${FADEC}/instrs.txt ${FADEC}/parseinstrs.py)
add_library(fadec STATIC ${FADEC}/encode2.c
    ${GENERATED}/fadec-encode2-public.inc ${GENERATED}/fadec-encode2-private.inc)
target_include_directories(fadec PUBLIC ${FADEC} ${GENERATED})

# disarm: the AArch64 encoder, its tables generated from desc.txt.
set(DISARM ${VENDOR}/deps/disarm)
add_custom_command(
    OUTPUT ${GENERATED}/disarm64-public.inc ${GENERATED}/disarm64-private.inc
    COMMAND Python3::Interpreter ${DISARM}/parse.py
        ${GENERATED}/disarm64-public.inc ${GENERATED}/disarm64-private.inc ${DISARM}/desc.txt
        --features all --feature-desc ${DISARM}/feat.txt --encode-in-header
    DEPENDS ${DISARM}/desc.txt ${DISARM}/feat.txt ${DISARM}/parse.py)
add_library(disarm64 STATIC ${DISARM}/classify.c ${DISARM}/decode.c ${DISARM}/encode.c ${DISARM}/format.c
    ${GENERATED}/disarm64-public.inc ${GENERATED}/disarm64-private.inc)
target_include_directories(disarm64 PUBLIC ${DISARM} ${GENERATED})

# The TPDE framework. Logging stays on: its error messages are what jaic reports when TPDE
# cannot compile a function. spdlog is used header-only.
set(TPDE ${VENDOR}/tpde)
add_library(tpde STATIC
    ${TPDE}/src/Assembler.cpp
    ${TPDE}/src/AssemblerElf.cpp
    ${TPDE}/src/base.cpp
    ${TPDE}/src/ElfMapper.cpp
    ${TPDE}/src/FunctionWriter.cpp
    ${TPDE}/src/StringTable.cpp
    ${TPDE}/src/ValueAssignment.cpp
    ${TPDE}/src/util/SmallVector.cpp
    ${TPDE}/src/x64/FunctionWriterX64.cpp
    ${TPDE}/src/arm64/FunctionWriterA64.cpp)
target_include_directories(tpde PUBLIC ${TPDE}/include ${VENDOR}/deps/spdlog/include)
target_compile_definitions(tpde PUBLIC TPDE_LOGGING SPDLOG_NO_EXCEPTIONS SPDLOG_USE_STD_FORMAT FMT_EXCEPTIONS=0)
target_link_libraries(tpde PUBLIC fadec disarm64)

# tpde-encodegen derives the instruction encoders from LLVM's machine code for encode_template.c.
set(ENCODEGEN ${VENDOR}/tpde-encodegen/src)
add_executable(tpde_encodegen
    ${ENCODEGEN}/main.cpp ${ENCODEGEN}/encode_gen.cpp ${ENCODEGEN}/arm64/Target.cpp ${ENCODEGEN}/x64/Target.cpp)
target_include_directories(tpde_encodegen SYSTEM PRIVATE ${LLVM_INCLUDE_DIRS})
target_include_directories(tpde_encodegen PRIVATE ${ENCODEGEN})
target_compile_definitions(tpde_encodegen PRIVATE ${LLVM_DEFINITIONS_LIST})
if (NOT LLVM_ENABLE_RTTI)
    target_compile_options(tpde_encodegen PRIVATE -fno-rtti)
endif ()
if (TARGET LLVM)
    target_link_libraries(tpde_encodegen PRIVATE LLVM)
else ()
    llvm_map_components_to_libnames(ENCODEGEN_LLVM_LIBS core codegen irreader irprinter passes mc support
        targetparser asmparser asmprinter bitreader bitstreamreader X86 AArch64)
    target_link_libraries(tpde_encodegen PRIVATE ${ENCODEGEN_LLVM_LIBS})
endif ()

set(TEMPLATE ${VENDOR}/tpde-llvm/src/encode_template.c)
set(TEMPLATE_IR ${VENDOR}/tpde-llvm/src/encode_template.ll)
foreach (pair "x64;x86_64-linux;x86-64-v4" "arm64;aarch64;armv8.1-a")
    list(GET pair 0 name)
    list(GET pair 1 triple)
    list(GET pair 2 march)
    add_custom_command(
        OUTPUT ${GENERATED}/encode_template_${name}.bc
        COMMAND ${TPDE_CLANG} -c -emit-llvm -ffreestanding -fcf-protection=none -O3 -fomit-frame-pointer
            -fno-math-errno --target=${triple} -march=${march}
            -o ${GENERATED}/encode_template_${name}.bc ${TEMPLATE}
        DEPENDS ${TEMPLATE})
    add_custom_command(
        OUTPUT ${GENERATED}/encode_template_${name}.hpp
        COMMAND tpde_encodegen -o ${GENERATED}/encode_template_${name}.hpp
            ${GENERATED}/encode_template_${name}.bc ${TEMPLATE_IR}
        DEPENDS tpde_encodegen ${GENERATED}/encode_template_${name}.bc ${TEMPLATE_IR})
endforeach ()

# TPDE-LLVM and the entry point. LLVM itself is linked by the Rust side (inkwell's llvm-sys).
set(TPDE_LLVM ${VENDOR}/tpde-llvm)
add_library(tpde_llvm STATIC
    ${TPDE_LLVM}/src/JITMapper.cpp
    ${TPDE_LLVM}/src/LLVMAdaptor.cpp
    ${TPDE_LLVM}/src/LLVMCompiler.cpp
    ${TPDE_LLVM}/src/x64/LLVMCompilerX64.cpp
    ${TPDE_LLVM}/src/arm64/LLVMCompilerArm64.cpp
    ${CMAKE_CURRENT_SOURCE_DIR}/src/shim.cpp
    ${GENERATED}/encode_template_x64.hpp
    ${GENERATED}/encode_template_arm64.hpp)
target_include_directories(tpde_llvm SYSTEM PRIVATE ${LLVM_INCLUDE_DIRS})
target_include_directories(tpde_llvm PRIVATE ${TPDE_LLVM}/include ${TPDE_LLVM}/src ${GENERATED})
target_compile_definitions(tpde_llvm PRIVATE ${LLVM_DEFINITIONS_LIST} TPDE_LLVM_X64 TPDE_LLVM_ARM64)
if (NOT LLVM_ENABLE_RTTI)
    target_compile_options(tpde_llvm PRIVATE -fno-rtti)
endif ()
target_link_libraries(tpde_llvm PUBLIC tpde_capture)

# TPDE's messages, captured per thread for both entry points.
add_library(tpde_capture STATIC ${CMAKE_CURRENT_SOURCE_DIR}/src/capture.cpp)
target_link_libraries(tpde_capture PUBLIC tpde)

# The compiler for the flat jaic IR (jai_tpde.h). It uses the x86-64 encoders derived from the
# template, not LLVM.
add_library(tpde_jai STATIC
    ${CMAKE_CURRENT_SOURCE_DIR}/src/jai/JaiCompilerX64.cpp
    ${GENERATED}/encode_template_x64.hpp)
target_include_directories(tpde_jai PRIVATE ${CMAKE_CURRENT_SOURCE_DIR}/src/jai ${CMAKE_CURRENT_SOURCE_DIR}/src ${GENERATED})
target_link_libraries(tpde_jai PUBLIC tpde_capture)
