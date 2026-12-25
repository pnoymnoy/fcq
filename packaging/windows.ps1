# Windows release: dist/fcq/ (fcq.exe, Qt via windeployqt, the MSVC runtime, tools/ with gallery-dl)
# zipped as dist/fcq-<version>-windows-x64-portable.zip and as an installer,
# dist/fcq-<version>-windows-x64-setup.exe (packaging/fcq.iss). Needs Qt's bin folder on PATH
# (windeployqt), the Visual Studio C++ tools, LLVM's bin folder on PATH (clang-cl and lld-link, same
# major version as rustc's LLVM, or newer) and Inno Setup 6. CI and the test VM both run this.
# FCQ_FEATURES=typing-opens-pm: the build with that option.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location (Join-Path $PSScriptRoot '..')

# Rust and C++ are optimized together by the linker (lld-link), as on Linux. clang-cl's objects use
# the official MSVC Qt's ABI.
$env:CC = $env:CXX = 'clang-cl'
$env:CFLAGS = $env:CXXFLAGS = '-flto -march=x86-64-v2'
$version = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages[0].version
# The symbols stay out of the zip and installer in a .pdb for reading crash reports. The .exe names
# it by its released name (/PDBALTPATH) so debuggers find it.
$pdb = "fcq-$version-windows-x64.pdb"
$env:RUSTFLAGS = "-Clinker-plugin-lto -Ctarget-cpu=x86-64-v2 -Clink-arg=/PDBALTPATH:$pdb"
# lld-link links everything, build scripts too (the C code they build has Clang's bitcode: link.exe can't read it).
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = 'lld-link'
# --target, so the flags reach the program alone, not build scripts and proc macros (linker-plugin
# LTO can't do those: they are DLLs).
$target = 'x86_64-pc-windows-msvc'
$features = if ($env:FCQ_FEATURES) { @('--features', $env:FCQ_FEATURES) } else { @() }
cargo build --locked --profile dist --target $target -p fcq @features
$built = "$(if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' })/$target/dist"
$out = 'dist/fcq'
if (Test-Path dist) { Remove-Item -Recurse -Force dist }
New-Item -ItemType Directory "$out/tools" | Out-Null
Copy-Item "$built/fcq.exe" $out
# Not deployed: Mesa's software OpenGL (Qt Quick uses Direct3D 11, which has its own fallback), the
# D3D compiler (Windows 10+ has it), the QML debugger.
windeployqt --release --qmldir app/qml --no-compiler-runtime --no-opengl-sw --no-system-d3d-compiler --skip-plugin-types qmltooling "$out/fcq.exe"
# The MSVC runtime "app-local" next to the program (Microsoft allows it), so nothing needs
# installing.
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -property installationPath
$crt = Get-ChildItem "$vs\VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT" | Sort-Object FullName | Select-Object -Last 1
Copy-Item "$crt\*.dll" $out
# gallery-dl's dev build (with a yt-dlp inside), 64-bit, no runtime of its own (checked on a bare
# Windows 10), from the release page that licenses/gallery-dl.txt names.
$pin = ConvertFrom-StringData (Get-Content -Raw packaging/pins.env)
$gdl = "https://github.com/gdl-org/builds/releases/tag/$($pin.GDL_TAG)"
curl.exe -fsSL --retry 3 -o "$out/tools/gallery-dl.exe" "$($gdl -replace '/tag/', '/download/')/gallery-dl_windows.exe"
if ((Get-FileHash "$out/tools/gallery-dl.exe").Hash -ne $pin.GDL_WINDOWS_SHA256) { throw "gallery-dl.exe isn't the pinned file" }
Copy-Item -Recurse packaging/licenses "$out/licenses"
python -I packaging/licenses.py "$out/licenses/rust-crates.txt"
Copy-Item LICENSE "$out/licenses/LICENSE.txt"
"tools/gallery-dl.exe is the build at $gdl" | Set-Content "$out/licenses/gallery-dl.txt"
New-Item -ItemType Directory "$out/licenses/qt" | Out-Null
Copy-Item "$(qtpaths --query QT_INSTALL_PREFIX)/sbom/*[0-9].spdx" "$out/licenses/qt"
if (-not (Get-ChildItem "$out/licenses/qt")) { throw "Qt's SBOMs weren't found" }

Copy-Item "$built/fcq.pdb" "dist/$pdb"
@"
This copy of FCQ is portable: it keeps its settings, logs and caches in the "data" folder next to
this file, so the whole folder can move to another computer or a USB stick.

Delete this file to keep them where an installed FCQ does (%APPDATA% and %LOCALAPPDATA%) instead.
Saved passwords stay in each computer's Windows Credential Manager, instead of this directory.
"@ | Set-Content "$out/portable.txt"
Compress-Archive $out "dist/fcq-$version-windows-x64-portable.zip"
Remove-Item "$out/portable.txt"
$iscc = (Get-Command ISCC.exe -ErrorAction SilentlyContinue)?.Source ?? "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
& $iscc /Q "/DVersion=$version" packaging/fcq.iss
