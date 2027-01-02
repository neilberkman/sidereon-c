cmake_minimum_required(VERSION 3.24)
project(Sidereon LANGUAGES NONE)

# For add_subdirectory and FetchContent, keep a private prefix in the build tree.
find_package(Python3 3.8 REQUIRED COMPONENTS Interpreter)
set(prefix "${CMAKE_CURRENT_BINARY_DIR}/sidereon")
execute_process(
    COMMAND "${CMAKE_COMMAND}" -E env --unset=DESTDIR
            "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/install.py" --prefix "${prefix}"
    COMMAND_ERROR_IS_FATAL ANY)
set(Sidereon_DIR "${prefix}/lib/cmake/Sidereon")
find_package(Sidereon CONFIG REQUIRED GLOBAL NO_DEFAULT_PATH)
