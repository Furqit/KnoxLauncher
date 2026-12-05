#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
bin_dir=${1:-"$root/target/x86_64-pc-windows-msvc/release"}
stage="$root/dist/windows-installer"
name="knox-launcher-${version}-windows-x86_64-setup"

if [ ! -f "$bin_dir/knox-launcher.exe" ] || [ ! -f "$bin_dir/knox-steam.exe" ]; then
    echo "missing Windows binaries in $bin_dir" >&2
    exit 1
fi

if grep -aq 'shaders.hlsl' "$bin_dir/knox-launcher.exe"; then
    echo "knox-launcher.exe contains runtime shader paths; build without debug assertions" >&2
    exit 1
fi

rm -rf "$stage"
mkdir -p "$stage"
cp "$bin_dir/knox-launcher.exe" "$bin_dir/knox-steam.exe" "$stage/"
cp "$root/LICENSE" "$stage/LICENSE"
cp "$root/assets/fonts/OFL.txt" "$stage/OFL.txt"
cp "$root/assets/fonts/APACHE-2.0.txt" "$stage/APACHE-2.0.txt"

if [ -f "$root/assets/knox-launcher.ico" ]; then
    cp "$root/assets/knox-launcher.ico" "$stage/knox-launcher.ico"
else
    inkscape "$root/assets/knox-logo.svg" --export-type=png \
        --export-filename="$stage/icon.png" --export-width=256 >/dev/null 2>&1
    convert "$stage/icon.png" -background none -gravity center -extent 256x256 "$stage/icon.png"
    convert "$stage/icon.png" -define icon:auto-resize=256,128,64,48,32,16 "$stage/knox-launcher.ico"
    rm -f "$stage/icon.png"
fi

runtime_src=${VCRUNTIME_DIR:-}
if [ -z "$runtime_src" ] && [ -d "C:/Windows/System32" ]; then
    runtime_src="C:/Windows/System32"
fi
runtime_files=""
runtime_deletes=""
if [ -z "$runtime_src" ] || [ ! -f "$runtime_src/vcruntime140.dll" ]; then
    echo "missing vcruntime140.dll; set VCRUNTIME_DIR" >&2
    exit 1
fi
cp "$runtime_src/vcruntime140.dll" "$stage/"
runtime_files='  File "vcruntime140.dll"'
runtime_deletes='  Delete "$INSTDIR\vcruntime140.dll"'
if [ -f "$runtime_src/vcruntime140_1.dll" ]; then
    cp "$runtime_src/vcruntime140_1.dll" "$stage/"
    runtime_files="$runtime_files"$'\n''  File "vcruntime140_1.dll"'
    runtime_deletes="$runtime_deletes"$'\n''  Delete "$INSTDIR\vcruntime140_1.dll"'
fi

cat > "$stage/installer.nsi" <<EOF
Unicode true
!include "MUI2.nsh"

!define APPNAME "Knox Launcher"
!define VERSION "${version}"

Name "\${APPNAME}"
OutFile "${name}.exe"
InstallDir "\$LOCALAPPDATA\\Programs\\Knox Launcher"
InstallDirRegKey HKCU "Software\\KnoxLauncher" "InstallDir"
RequestExecutionLevel user
Icon "knox-launcher.ico"
UninstallIcon "knox-launcher.ico"
BrandingText "\${APPNAME} \${VERSION}"

!define MUI_ICON "knox-launcher.ico"
!define MUI_UNICON "knox-launcher.ico"

!insertmacro MUI_PAGE_LICENSE "LICENSE"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "Install"
  SetShellVarContext current
  SetOutPath "\$INSTDIR"
  File "knox-launcher.exe"
  File "knox-steam.exe"
  File "knox-launcher.ico"
  File "LICENSE"
  File "OFL.txt"
  File "APACHE-2.0.txt"
${runtime_files}

  WriteRegStr HKCU "Software\\KnoxLauncher" "InstallDir" "\$INSTDIR"
  CreateShortcut "\$SMPROGRAMS\\Knox Launcher.lnk" "\$INSTDIR\\knox-launcher.exe" "" "\$INSTDIR\\knox-launcher.ico"
  CreateShortcut "\$DESKTOP\\Knox Launcher.lnk" "\$INSTDIR\\knox-launcher.exe" "" "\$INSTDIR\\knox-launcher.ico"
  WriteUninstaller "\$INSTDIR\\Uninstall.exe"

  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KnoxLauncher" "DisplayName" "\${APPNAME}"
  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KnoxLauncher" "DisplayVersion" "\${VERSION}"
  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KnoxLauncher" "Publisher" "Furq"
  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KnoxLauncher" "DisplayIcon" "\$INSTDIR\\knox-launcher.ico"
  WriteRegStr HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KnoxLauncher" "UninstallString" '"\$INSTDIR\\Uninstall.exe"'
  WriteRegDWORD HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KnoxLauncher" "NoModify" 1
  WriteRegDWORD HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KnoxLauncher" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "\$INSTDIR\\knox-launcher.exe"
  Delete "\$INSTDIR\\knox-steam.exe"
  Delete "\$INSTDIR\\knox-launcher.ico"
  Delete "\$INSTDIR\\LICENSE"
  Delete "\$INSTDIR\\OFL.txt"
  Delete "\$INSTDIR\\APACHE-2.0.txt"
${runtime_deletes}
  Delete "\$INSTDIR\\Uninstall.exe"
  RMDir "\$INSTDIR"

  Delete "\$SMPROGRAMS\\Knox Launcher.lnk"
  Delete "\$DESKTOP\\Knox Launcher.lnk"

  DeleteRegKey HKCU "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\KnoxLauncher"
  DeleteRegKey HKCU "Software\\KnoxLauncher"
SectionEnd
EOF

makensis=${MAKENSIS:-}
if [ -z "$makensis" ]; then
    if command -v makensis >/dev/null 2>&1; then
        makensis=makensis
    elif [ -f "/c/Program Files (x86)/NSIS/makensis.exe" ]; then
        makensis="/c/Program Files (x86)/NSIS/makensis.exe"
    else
        echo "makensis not found; set MAKENSIS" >&2
        exit 1
    fi
fi

case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*)
        ( cd "$stage" && "$makensis" -V2 installer.nsi )
        ;;
    *)
        if [ "${makensis##*.}" = "exe" ]; then
            ( cd "$stage" && WINEDEBUG=-all wine "$makensis" /V2 installer.nsi )
        else
            ( cd "$stage" && "$makensis" -V2 installer.nsi )
        fi
        ;;
esac

mv "$stage/$name.exe" "$root/dist/$name.exe"
rm -rf "$stage"
echo "$root/dist/$name.exe"
