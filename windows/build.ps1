# SPDX-License-Identifier: GPL-3.0-only
$ErrorActionPreference='Stop'
$portable=Test-Path -LiteralPath "$PSScriptRoot\Cargo.toml"
if ($portable) {Push-Location $PSScriptRoot} else {Push-Location (Split-Path -Parent $PSScriptRoot)}
try {
    cargo build --release --locked --offline
    if ($LASTEXITCODE) {throw 'Rust build failed.'}
    $bin=if ($portable) {'.\opticharge-core.exe'} else {'windows\src\opticharge-core.exe'}
    Copy-Item -LiteralPath 'target\release\opticharge-core.exe' -Destination $bin
    foreach ($test in 'Schedule.Tests.ps1','Sync.Tests.ps1') {
        powershell.exe -NoProfile -NonInteractive -File "$PSScriptRoot\tests\$test"
        if ($LASTEXITCODE) {throw "Failed $test"}
    }
    if ($portable) {Write-Output 'Engine rebuilt in this folder.'; return}
    $null=New-Item -ItemType Directory -Force outputs
    # Distribute the exact Rust source with the Windows binary.
    $archive='outputs\OptiCharge-Windows-1.2.0-rc.1.zip'
    Compress-Archive -Path 'windows\src\*','windows\tests','windows\README.md','windows\build.ps1','core','Cargo.toml','Cargo.lock','LICENSE' -DestinationPath $archive -Force
    Write-Output $archive
} finally {Pop-Location}
