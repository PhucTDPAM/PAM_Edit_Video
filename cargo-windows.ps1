# Runs cargo in src\ with the Visual Studio environment and ..\pamedit-deps
# loaded: for check, test and quick builds while working.
#
#   .\cargo-windows.ps1 check --package=pamedit --profile quick
#   .\cargo-windows.ps1 test --package=pamedit-media --profile quick
#   .\cargo-windows.ps1 run --package=pamedit --profile quick
#
# Write packages as --package=NAME: PowerShell takes -p for its own.

param([Parameter(ValueFromRemainingArguments = $true)] [string[]] $CargoArgs)
$ErrorActionPreference = "Continue"
. "$PSScriptRoot\scripts\windows-env.ps1"
Import-VsEnvironment
Import-PameditDeps $PSScriptRoot
Set-Location "$PSScriptRoot\src"
& cargo @CargoArgs
exit $LASTEXITCODE
