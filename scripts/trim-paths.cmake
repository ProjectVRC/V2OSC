# Keeps the build folder, which often holds a user name, out of __FILE__ in C and C++ code. Used by .cargo/config.toml.
file(TO_NATIVE_PATH "${CMAKE_SOURCE_DIR}" V2OSC_NATIVE_SOURCE)
if(MSVC)
    add_compile_options("$<$<COMPILE_LANGUAGE:C,CXX>:/d1trimfile:${V2OSC_NATIVE_SOURCE}>")
else()
    add_compile_options("$<$<COMPILE_LANGUAGE:C,CXX>:-ffile-prefix-map=${V2OSC_NATIVE_SOURCE}=.>")
endif()
