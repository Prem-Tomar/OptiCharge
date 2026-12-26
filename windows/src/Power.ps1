. "$PSScriptRoot\MyAsus.ps1"
function Get-BatteryReading {
    Add-Type -AssemblyName System.Windows.Forms
    $p=[System.Windows.Forms.SystemInformation]::PowerStatus
    $status=$p.BatteryChargeStatus
    $level=[int][Math]::Round(100*$p.BatteryLifePercent)
    if ($level -gt 100 -or $level -lt 0 -or $status -eq 255 -or ([int]$status -band 128)) {$level=-1}
    $ac=if ($p.PowerLineStatus -eq 'Online') {$true} elseif ($p.PowerLineStatus -eq 'Offline') {$false} else {$null}
    $charging=([int]$status -band 8) -ne 0
    $design=0; $capacity=0
    try {
        $report=[Windows.Devices.Power.Battery,Windows,ContentType=WindowsRuntime]::AggregateBattery.GetReport()
        $design=[int]$report.DesignCapacityInMilliwattHours
        $capacity=[int]$report.FullChargeCapacityInMilliwattHours
    } catch {}
    $health=if ($design -gt 0 -and $capacity -gt 0) { [Math]::Round(100*$capacity/$design,1).ToString()+'%' } else {'Unavailable'}
    [pscustomobject]@{Level=$level; AC=$ac; Charging=$charging; Full=($level -eq 100)
        Design=$design; Capacity=$capacity; Health=$health}
}
function Get-LocalModel {
    $bios=Get-ItemProperty -LiteralPath 'HKLM:\HARDWARE\DESCRIPTION\System\BIOS'
    [pscustomobject]@{Name=$bios.SystemProductName; Asus=($bios.SystemManufacturer -match '^ASUS')}
}
function Get-SavedPlan {
    param([string]$File)
    if (!(Test-Path -LiteralPath $File)) {return $null}
    $state=Get-Content -LiteralPath $File -Raw -Encoding UTF8 | ConvertFrom-Json
    if (!$state -or $state.Base -notin (40..100) -or $state.Boost -notin 0,80,100 -or
        $state.Due80 -le 0 -or $state.Due100 -lt $state.Due80) {throw 'The OptiCharge plan is unreadable.'}
    return $state
}
function Get-AsusProvider {
    if (!(Get-LocalModel).Asus) {throw 'Only ASUS laptops are supported.'}
    $devices=@(Get-WmiObject -Namespace root\wmi -Class AsusAtkWmi_WMNB -ErrorAction Stop | Where-Object Active)
    if ($devices.Count -ne 1) {throw 'Expected one active ASUS System Control Interface.'}
    $device=$devices[0]
    $capability=$device.DSTS([uint32]0x00120057)
    $code=[uint32]$capability.device_status
    if (!(Test-ChargeCapability $code)) {throw ('ASUS does not advertise the threshold control (0x{0:X8}).' -f $code)}
    return $device
}
