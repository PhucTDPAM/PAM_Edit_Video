# PAM_Edit Video: the Visual Studio C++ environment for a build on Windows,
# for build-windows.ps1 and cargo-windows.ps1 (dot-source it, then call
# Import-VsEnvironment).
#
# On some machines vswhere finds no Visual Studio instance even with the
# Build Tools installed, so cargo cannot find link.exe / cl.exe and
# whisper-rs-sys's CMake fails with "could not find any instance of Visual
# Studio". This loads vcvars64.bat into the current session instead, and
# has CMake use Ninja, which takes the compiler from that environment.
# Nothing happens when cl.exe is already on the path (a Developer prompt).

function Import-VsEnvironment {
    if (Get-Command cl.exe -ErrorAction SilentlyContinue) { return }
    $vcvars = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft Visual Studio\*\*\VC\Auxiliary\Build\vcvars64.bat", "$env:ProgramFiles\Microsoft Visual Studio\*\*\VC\Auxiliary\Build\vcvars64.bat" -ErrorAction SilentlyContinue |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (-not $vcvars) { throw "Visual Studio C++ tools not found: install the Build Tools with 'Desktop development with C++'" }
    $env:Path = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer;$env:Path"
    & cmd /c "call `"$($vcvars.FullName)`" >nul && set" | ForEach-Object {
        if ($_ -match '^([^=]+)=(.*)$') { Set-Item "env:$($matches[1])" $matches[2] }
    }
    # The VS install's own Ninja, beside its CMake.
    $vsRoot = $vcvars.Directory.Parent.Parent.Parent.FullName
    $ninja = Join-Path $vsRoot "Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja"
    if (Test-Path $ninja) {
        $env:Path = "$ninja;$env:Path"
        $env:CMAKE_GENERATOR = "Ninja"
    }
}

# The prebuilt dependencies in ..\pamedit-deps on the environment, as
# build-windows.ps1 has always set them.
function Import-PameditDeps([string]$root) {
    $deps = Join-Path (Split-Path $root -Parent) "pamedit-deps"
    $ffmpeg = (Get-ChildItem $deps -Directory -Filter "ffmpeg-*win64*" -ErrorAction SilentlyContinue | Select-Object -First 1).FullName
    $ort = (Get-ChildItem $deps -Directory -Filter "onnxruntime-win-x64-*" -ErrorAction SilentlyContinue | Select-Object -First 1).FullName
    if (-not $ffmpeg -or -not $ort -or -not (Test-Path "$deps\llvm\bin")) { throw "missing dependency folders in $deps" }
    $env:FFMPEG_DIR = $ffmpeg
    $env:LIBCLANG_PATH = "$deps\llvm\bin"
    $env:ORT_LIB_LOCATION = "$ort\lib"
    $env:ORT_PREFER_DYNAMIC_LINK = "1"
    $env:ORT_DIR = $ort
    $env:SHERPA_ONNX_LIB_DIR = "$deps\sherpa-libs"
    $env:Path = "$env:USERPROFILE\.cargo\bin;$ffmpeg\bin;$ort\lib;$deps\sherpa-dlls;$env:Path"
    if (-not (Get-Command cmake -ErrorAction SilentlyContinue)) {
        $cmake = Get-ChildItem "$env:LOCALAPPDATA\Microsoft\WinGet\Packages\Kitware.CMake_*" -Recurse -Filter cmake.exe -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($cmake) { $env:Path = "$($cmake.DirectoryName);$env:Path" }
    }
}
