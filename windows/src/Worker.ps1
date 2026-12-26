# Runs only on explicit user request or through the optional installed task.
param(
    [Parameter(Mandatory=$true)][ValidateSet('Save','Check','Once','Cancel','Pause','Resume','Release')][string]$Action,
    [ValidateRange(0,100)][int]$Value=0
)
$ErrorActionPreference='Stop'
$root=Join-Path $env:ProgramFiles 'OptiCharge'
if ($PSScriptRoot -ne $root) { throw 'Use the installed copy of the charging worker.' }
. "$PSScriptRoot\Plan.ps1"
. "$PSScriptRoot\Power.ps1"
$planFile=Join-Path $root 'plan.json'
$problem=Join-Path $root 'last-error.txt'
$lock=$null
$synced=$false
$applied=$false
$committed=$false
$preferenceFile=Get-PreferencePath
try {
    for ($i=0; $i -lt 30; $i++) {
        try { $lock=[IO.File]::Open("$root\worker.lock",'OpenOrCreate','ReadWrite','None'); break }
        catch [IO.IOException] {Start-Sleep -Milliseconds 200}
    }
    if (!$lock) {throw 'OptiCharge is busy. Try again.'}
    $old=Get-SavedPlan $planFile
    if (!$old -and $Action -in 'Check','Release') {return}
    $now=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $boot=(Get-CimInstance -ClassName Win32_OperatingSystem -Property LastBootUpTime).LastBootUpTime.ToUniversalTime().ToString('yyyyMMddHHmmss')
    $power=Get-BatteryReading
    $vendor=Get-MyAsusCeiling
    $prior=if ($old) {[int]$old.LastTarget} elseif ($vendor) {$vendor} else {100}
    if ($Action -eq 'Release') {
        $target=if ($old.Original -in (40..100)) {[int]$old.Original} else {100}
        $write=$true
    } else {
        $decision=Get-ChargeDecision $old $Action $Value $now $boot $power
        $state=$decision.Plan; $target=[int]$decision.Target; $write=$decision.Write
        if (!$state.Original -and $vendor) { $state.Original=$vendor }
        # A matching saved plan alone is insufficient when another app resets charging.
        if ($power.AC -and $now-$state.LastWrite -ge 600) {$write=$true}
    }
    $conflict=$vendor -and $vendor -ne $target
    $write=$write -or $conflict -or (Test-Path -LiteralPath $problem)
    if (!$vendor -and (Test-Path -LiteralPath $preferenceFile) -and !$old) {
        throw 'Cannot safely identify the MyASUS charge setting. No changes made.'
    }
    if ($write) {
        if ($power.Level -lt 0 -or $target -notin (40..100)) {throw 'Missing battery or invalid target.'}
        $device=Get-AsusProvider
        if ($conflict) {
            $synced=Set-ChargePreference -File $preferenceFile -Target $target -Expected $vendor
        }
        # The sole supported setting is the ASUS charge ceiling, as an integer percentage.
        $reply=$device.DEVS([uint32]0x00120057,[uint32]$target)
        if ($null -eq $reply.result -or [uint32]$reply.result -ne 1) {throw "ASUS did not accept the $target% request."}
        $applied=$true
        if ($Action -ne 'Release') {
            $state.LastTarget=$target; $state.LastWrite=$now; $state.LastBoot=$boot
        }
    }
    if ($Action -eq 'Release') {Remove-Item -LiteralPath $planFile}
    elseif (($old | ConvertTo-Json -Compress) -ne ($state | ConvertTo-Json -Compress)) {
        $temp="$planFile.new"
        $state | ConvertTo-Json | Set-Content -LiteralPath $temp -Encoding UTF8
        if ([IO.File]::Exists($planFile)) {[IO.File]::Replace($temp,$planFile,"$planFile.bak")}
        else {[IO.File]::Move($temp,$planFile)}
    }
    $committed=$true
    if ($Action -ne 'Release' -and $state.Original -and (Get-MyAsusCeiling) -ne $target) {
        throw 'MyASUS sync pending. OptiCharge will retry while the protection task is active.'
    }
    if ($write -and (Test-Path -LiteralPath $problem)) {Remove-Item -LiteralPath $problem}
} catch {
    $message=$_.Exception.Message
    if (!$committed) {
        if ($synced) {
            try { $null=Set-ChargePreference -File $preferenceFile -Target $vendor -Expected $target }
            catch { $message+=' Check the MyASUS setting. Automatic rollback failed.' }
        }
        if ($applied) {
            try {
                if ($prior -notin (40..100) -or $device.DEVS([uint32]0x00120057,[uint32]$prior).result -ne 1) {throw 'Rollback rejected.'}
            } catch { $message+=' Check the hardware limit. Automatic rollback failed.' }
        }
    }
    if ($lock) {Set-Content -LiteralPath $problem -Value $message -Encoding UTF8}
    if ($committed) {return}
    exit 1
} finally { if ($lock) {$lock.Dispose()} }
