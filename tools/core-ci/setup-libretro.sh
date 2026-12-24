#!/usr/bin/env bash
# Sourced by the Forgejo worker. Keep installations private to this job.
case "$CORE_TARGET" in
  x86_64-unknown-linux-gnu)
    command -v g++ >/dev/null
    printf '#include <zlib.h>\n' | gcc -E -x c - >/dev/null
    if [[ $CORE_PLUGIN == ppsspp ]]; then
      printf '#include <GL/gl.h>\n#include <X11/Xlib.h>\n' | gcc -E -x c - >/dev/null
    fi
    ;;
  *-linux-android)
    ndk=30.0.16248370
    export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-${ANDROID_HOME:-}/ndk/$ndk}}"
    grep -Fq "$ndk" "$ANDROID_NDK_HOME/source.properties"
    export SHINKI_EMU_ANDROID_NATIVE_API=28
    if [[ "$CORE_TARGET" == aarch64-linux-android && "$CORE_PLUGIN" == ppsspp ]]; then
      git -C producer/ext/libadrenotools submodule update --init -- lib/linkernsbypass
    fi
    ;;
  *-linux-ohos)
    if [[ -z "${OHOS_SDK_NATIVE:-}" ]]; then
      (
        cd "$job"
        base=https://github.com/ErBWs/ohos-sdk/releases/download/26.0.0.821
        for part in aa ab; do
          curl -fsSL --retry 3 --proto '=https' --proto-redir '=https' --max-time 1200 \
            "$base/ohos-sdk-linux-amd64.tar.gz.$part" -o "sdk.$part"
        done
        sha256sum -c <<'DIGESTS'
4321eb328558169e9531594139910a42b1c88057fb09f852be85ff2487e6adbc  sdk.aa
26e9ae251e761fbc9ec4e7ad780b5b291130e7824af2324167530941e11ad592  sdk.ab
DIGESTS
        mkdir ohos-sdk
        cat sdk.aa sdk.ab | tar -xzf - -C ohos-sdk --wildcards '*/openharmony/native/*'
      )
      export OHOS_SDK_NATIVE="$job/ohos-sdk/command-line-tools/sdk/default/openharmony/native"
    fi
    test -x "$OHOS_SDK_NATIVE/llvm/bin/clang++"
    test -d "$OHOS_SDK_NATIVE/sysroot/usr/lib/${CORE_TARGET/-unknown/}"
    ;;
  x86_64-pc-windows-msvc)
    if [[ "$CORE_PLUGIN" == ppsspp ]]; then
      vswhere='/c/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe'
      vs=$("$vswhere" -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | tr -d '\r')
      test -n "$vs"
      printf '@echo off\r\ncall "%s\\VC\\Auxiliary\\Build\\vcvars64.bat" >nul || exit /b 1\r\nset VSINSTALLDIR\r\nset VCToolsInstallDir\r\nset VCToolsRedistDir\r\nset WindowsSdkDir\r\nset WindowsSDKVersion\r\nset INCLUDE\r\nset LIB\r\n' "$vs" > init-vc.cmd
      MSYS2_ARG_CONV_EXCL='*' cmd.exe /d /c init-vc.cmd > vc-vars
      while IFS='=' read -r k v; do
        case "${k,,}" in
          vsinstalldir|vctoolsinstalldir|vctoolsredistdir|windowssdkdir|windowssdkversion|include|lib|libpath)
            export "$k=${v%$'\r'}" ;;
        esac
      done < vc-vars
      export SHINKI_MSYS="${SHINKI_MSYS:-$(cygpath -m /usr/bin/bash.exe)}"
      if [[ -z "${SHINKI_MAKE:-}" ]]; then
        curl -fsSL --retry 3 https://repo.msys2.org/msys/x86_64/make-4.4.1-2-x86_64.pkg.tar.zst -o make.zst
        echo '2408af61717dae87b00c855b132769a125c708907fc94a46bb16dae076113e5c  make.zst' | sha256sum -c -
        tar -xf make.zst usr/bin/make.exe
        export SHINKI_MAKE="$(cygpath -m "$PWD/usr/bin/make.exe")"
      fi
    else
      for tool in make g++; do command -v "$tool"; done
    fi
    ;;
  wasm32-unknown-emscripten)
    if ! emcc --version 2>/dev/null | grep -F '6.0.6' >/dev/null; then
      fetch_pin emsdk https://github.com/emscripten-core/emsdk.git 9981799f744be74ac67b1c1813ff172f63be0630
      emsdk/emsdk install 6.0.6
      emsdk/emsdk activate 6.0.6
      source emsdk/emsdk_env.sh
    fi
    fetch_pin manager https://github.com/Project-Shinkirou/ShinkiEMU.git 7adbee3900d7bdc53e78d1cd34730be0cc73b5e2
    ;;
  *-apple-*) xcodebuild -version ;;
  *) exit 1 ;;
esac
