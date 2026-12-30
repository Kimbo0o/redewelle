# Read by CMake when building whisper.cpp (see config.toml). With Visual Studio, the `cmake` crate
# replaces the release flags and drops the optimization, which makes transcription about 12 times
# slower.
if(MSVC)
  string(APPEND CMAKE_C_FLAGS_RELEASE " /O2 /DNDEBUG")
  string(APPEND CMAKE_CXX_FLAGS_RELEASE " /O2 /DNDEBUG")
endif()
