#!/bin/bash
# 在沙盒 Git Bash 中模拟 vcvars64.bat：补齐被剥离的 Windows 系统环境变量，
# 并为 rustc/link 配置 MSVC + Windows SDK 的 PATH / INCLUDE / LIB。
# 用法：source scripts/msvc_env.sh && cargo check

MSVC_ROOT="C:\\Program Files\\Microsoft Visual Studio\\18\\Community"
MSVC_VER="14.51.36231"
SDK_ROOT="C:\\Program Files (x86)\\Windows Kits\\10"
SDK_VER="10.0.26100.0"

# ---- 系统级环境变量（沙盒中被清空，rustc/vswhere/rc 依赖它们）----
export ProgramFiles='C:\Program Files'
export ProgramData='C:\ProgramData'
export SystemRoot='C:\Windows'
export windir='C:\Windows'
export ComSpec='C:\Windows\system32\cmd.exe'
export APPDATA='C:\Users\jdm\AppData\Roaming'
export LOCALAPPDATA='C:\Users\jdm\AppData\Local'
export USERPROFILE='C:\Users\jdm'
export HOMEDRIVE='C:'
export HOMEPATH='\Users\jdm'
env "ProgramFiles(x86)=C:\Program Files (x86)" >/dev/null 2>&1 || true

# ---- MSVC / SDK 工具进 PATH ----
MSVC_BIN="/c/Program Files/Microsoft Visual Studio/18/Community/VC/Tools/MSVC/${MSVC_VER}/bin/Hostx64/x64"
SDK_BIN="/c/Program Files (x86)/Windows Kits/10/bin/${SDK_VER}/x64"
export PATH="$MSVC_BIN:$SDK_BIN:$PATH"

# ---- INCLUDE / LIB（Windows 格式，供 cl/link 使用）----
export INCLUDE="\
${MSVC_ROOT}\\VC\\Tools\\MSVC\\${MSVC_VER}\\include;\
${SDK_ROOT}\\Include\\${SDK_VER}\\ucrt;\
${SDK_ROOT}\\Include\\${SDK_VER}\\um;\
${SDK_ROOT}\\Include\\${SDK_VER}\\shared;\
${SDK_ROOT}\\Include\\${SDK_VER}\\winrt;\
${SDK_ROOT}\\Include\\${SDK_VER}\\cppwinrt"

export LIB="\
${MSVC_ROOT}\\VC\\Tools\\MSVC\\${MSVC_VER}\\lib\\x64;\
${SDK_ROOT}\\Lib\\${SDK_VER}\\ucrt\\x64;\
${SDK_ROOT}\\Lib\\${SDK_VER}\\um\\x64"

# ---- VS 定位辅助变量 ----
export VSINSTALLDIR="${MSVC_ROOT}\\"
export VCINSTALLDIR="${MSVC_ROOT}\\VC\\"
export VCToolsInstallDir="${MSVC_ROOT}\\VC\\Tools\\MSVC\\${MSVC_VER}\\"
export WindowsSdkDir="${SDK_ROOT}\\"
export WindowsSdkVersion="${SDK_VER}.0"
export UCRTVersion="${SDK_VER}"

echo "[msvc_env] PATH 已注入 MSVC(${MSVC_VER}) 与 SDK(${SDK_VER})"
