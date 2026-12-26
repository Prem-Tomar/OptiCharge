# SPDX-License-Identifier: GPL-3.0-only
# Isolated scheduled worker. Never load the Windows hardware adapter.
$ErrorActionPreference='Stop'
$source=Join-Path $PSScriptRoot '..\src'
if (!(Test-Path "$source\Worker.ps1")) {$source=Join-Path $PSScriptRoot '..'}
$area=Join-Path ([IO.Path]::GetTempPath()) ('opticharge-test-'+[Guid]::NewGuid().ToString('N'))
$folder=Join-Path $area 'OptiCharge'
$null=New-Item -ItemType Directory -Path $folder -Force
$file=Join-Path $folder 'fixture.ini'
function Assert-Test($ok,$label) {if (!$ok) {throw "Failed: $label"}}
try {
    foreach ($name in 'Worker.ps1','Plan.ps1','MyAsus.ps1','opticharge-core.exe') {
        Copy-Item -LiteralPath "$source\$name" -Destination $folder
    }
    . "$folder\MyAsus.ps1"
    Assert-Test (Test-ChargeCapability 0x00890000) 'additional BIOS flags'
    Assert-Test (!(Test-ChargeCapability 0x00880000)) 'missing presence bit'
    Assert-Test (!(Test-ChargeCapability 0)) 'no interface'
    $sample=('[Display]','value=11','[BatteryHealthCharging]','version=3','value=80','[Fan]','value=7','') -join [Environment]::NewLine
    foreach ($enc in [Text.Encoding]::Unicode,[Text.Encoding]::BigEndianUnicode,[Text.Encoding]::UTF8,[Text.Encoding]::ASCII) {
        [IO.File]::WriteAllText($file,$sample,$enc)
        $hash=(Get-FileHash $file).Hash
        Assert-Test (Set-ChargePreference $file 100 80) 'set 100'
        Assert-Test ([IO.File]::ReadAllText($file) -ceq $sample.Replace('value=80','value=100')) 'preserve unrelated settings'
        Assert-Test (Set-ChargePreference $file 80 100) 'restore'
        Assert-Test ((Get-FileHash $file).Hash -eq $hash) 'round trip'
    }
    foreach ($invalid in ($sample+$sample),'[Keyboard]','') {
        [IO.File]::WriteAllText($file,$invalid)
        $failed=$false
        try {$null=Set-ChargePreference $file 60 80} catch {$failed=$true}
        Assert-Test $failed 'ambiguous or missing value'
    }
    [IO.File]::WriteAllText($file,$sample,[Text.Encoding]::Unicode)
    @'
. "$PSScriptRoot\MyAsus.ps1"
function Get-PreferencePath { Join-Path $PSScriptRoot 'fixture.ini' }
function Get-SavedPlan($file) { if(Test-Path $file){Get-Content -Raw $file | ConvertFrom-Json} }
function Get-BatteryReading { [pscustomobject]@{Level=58;AC=$true;Charging=$false;Full=$false} }
function Get-CimInstance { [pscustomobject]@{LastBootUpTime=[datetime]'2026-01-01'} }
function Get-AsusProvider {
    $stub=[pscustomobject]@{Accept=!(Test-Path "$PSScriptRoot\reject")}
    $stub | Add-Member ScriptMethod DEVS {
        param($key,$amount)
        if ($key -ne 0x00120057 -or $amount -notin 40..100) {throw 'Invalid request'}
        [pscustomobject]@{result=[int]$this.Accept}
    }
    return $stub
}
'@ | Set-Content -LiteralPath "$folder\Power.ps1" -Encoding UTF8
    $savedProgramFiles=$env:ProgramFiles
    try {
        $env:ProgramFiles=$area
        function Exercise($mode,$val,$expected) {
            & "$folder\Worker.ps1" -Action $mode -Value $val
            if (Test-Path "$folder\last-error.txt") {throw (Get-Content "$folder\last-error.txt" -Raw)}
            Assert-Test ((Read-ChargePreference ([IO.File]::ReadAllBytes($file))).Value -eq $expected) $mode
        }
        Exercise Save 60 60
        $null=Set-ChargePreference $file 80 60
        Exercise Check 0 60
        Exercise Once 100 100
        $null=Set-ChargePreference $file 80 100
        Exercise Check 0 100
        Exercise Cancel 0 60
        Set-Content -LiteralPath "$folder\reject" -Value 'yes'
        & "$folder\Worker.ps1" -Action Save -Value 90
        Assert-Test ((Read-ChargePreference ([IO.File]::ReadAllBytes($file))).Value -eq 60) 'hardware rejection rollback'
        Assert-Test ((Get-Content "$folder\last-error.txt" -Raw) -match 'did not accept') 'rejection reported'
        Remove-Item -LiteralPath "$folder\reject"
        Exercise Release 0 80
        Assert-Test (!(Test-Path "$folder\plan.json")) 'release'
    } finally { $env:ProgramFiles=$savedProgramFiles }
    'MyASUS synchronization, rollback, firmware flags, and removal checks passed.'
} finally {
    if ((Resolve-Path -LiteralPath $area).Path -eq $area -and (Split-Path -Leaf $area) -match '^opticharge-test-[0-9a-f]{32}$') {
        Remove-Item -LiteralPath $area -Recurse -Force
    }
}
