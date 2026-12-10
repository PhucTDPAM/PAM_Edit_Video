# Publishes what make-installer.ps1 made as a release, so installed copies
# of PAM_Edit Video find it and update themselves.
#
#   .\build-windows.ps1
#   .\make-installer.ps1
#   .\publish-release.ps1 -Notes "What changed"
#
# The packages go to the public PhucTDPAM/PAM_Edit_Video-releases (no source
# there), which is the repository the app reads; the private source
# repository gets the same release for its own record. Needs gh, signed in.

param([string]$Notes = "")
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$version = (Select-String -Path "$root\src\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$out = "$root\installer"
$files = @(
    "$out\PAM_Edit_Video-$version-windows-x86_64-setup.exe",
    "$out\PAM_Edit_Video-$version-windows-x86_64-portable.zip",
    "$out\v$version\manifest.json"
)
foreach ($file in $files) { if (-not (Test-Path $file)) { throw "missing $file: run make-installer.ps1 first" } }
if (-not $Notes) { $Notes = "PAM_Edit Video $version" }

gh release create "v$version" @files --repo PhucTDPAM/PAM_Edit_Video-releases --title "PAM_Edit Video $version" --notes $Notes
if ($LASTEXITCODE -ne 0) { throw "could not publish to PAM_Edit_Video-releases" }
gh release create "v$version" @files --repo PhucTDPAM/PAM_Edit_Video --target main --title "PAM_Edit Video $version" --notes $Notes
if ($LASTEXITCODE -ne 0) { throw "could not publish to PAM_Edit_Video" }
Write-Host "Published v$version"
