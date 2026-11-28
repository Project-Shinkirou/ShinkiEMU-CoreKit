set(VCPKG_TARGET_ARCHITECTURE arm64)
set(VCPKG_CRT_LINKAGE dynamic)
set(VCPKG_LIBRARY_LINKAGE static)
set(VCPKG_BUILD_TYPE release)
set(VCPKG_CMAKE_SYSTEM_NAME Android)
set(VCPKG_CMAKE_SYSTEM_VERSION 28)
set(VCPKG_MAKE_BUILD_TRIPLET "--host=aarch64-linux-android")
set(VCPKG_CMAKE_CONFIGURE_OPTIONS -DANDROID_ABI=arm64-v8a)

# The Android NDK does not provide fontconfig. Do not auto-detect the build host's copy.
if(PORT STREQUAL "libass")
    list(APPEND VCPKG_MESON_CONFIGURE_OPTIONS -Dfontconfig=disabled)
endif()

# Meson validates install prefixes with POSIX path semantics for Android.
if(CMAKE_HOST_WIN32 AND DEFINED CURRENT_PACKAGES_DIR)
    list(APPEND VCPKG_MESON_CONFIGURE_OPTIONS --prefix "//?/${CURRENT_PACKAGES_DIR}")
endif()
