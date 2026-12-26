# Called only by Install and save. Files executed by Task Scheduler live under Program Files.
param([Parameter(Mandatory=$true)][ValidateRange(40,100)][int]$Limit)
$ErrorActionPreference='Stop'
$root=Join-Path $env:ProgramFiles 'OptiCharge'
$task='OptiCharge Battery Check'
$ps=Join-Path $PSHOME 'powershell.exe'
$startup=Join-Path ([Environment]::GetFolderPath('CommonStartup')) 'OptiCharge.lnk'
$menu=Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'OptiCharge.lnk'
$created=$false; $registered=$false
try {
    $principal=[Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
    if (!$principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {throw 'Administrator rights required.'}
    if (Test-Path -LiteralPath $root) {throw 'An existing OptiCharge installation was found.'}
    if ((Get-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue) -or (Test-Path $startup) -or (Test-Path $menu)) {throw 'OptiCharge startup entries already exist.'}
    . "$PSScriptRoot\Power.ps1"
    $null=Get-AsusProvider
    if ((Get-BatteryReading).Level -lt 0) {throw 'No battery detected.'}
    $null=New-Item -Type Directory -Path $root -ErrorAction Stop
    $created=$true
    foreach ($name in 'OptiCharge.ps1','OptiCharge.ico','Plan.ps1','Power.ps1','MyAsus.ps1','Monitor.ps1','opticharge-core.exe','Worker.ps1','Window.xaml','Remove.ps1') {
        Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $root
    }
    $arguments='-NoProfile -NonInteractive -WindowStyle Hidden -File "'+$root+'\Monitor.ps1"'
    $job=New-ScheduledTaskAction -Execute $ps -Argument $arguments
    $boot=New-ScheduledTaskTrigger -AtStartup
    $repeat=New-ScheduledTaskTrigger -Once -At (Get-Date).AddMinutes(2) -RepetitionInterval (New-TimeSpan -Minutes 2)
    $options=New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -StartWhenAvailable -MultipleInstances IgnoreNew -ExecutionTimeLimit ([TimeSpan]::Zero)
    $null=Register-ScheduledTask -TaskName $task -Action $job -Trigger @($boot,$repeat) -User SYSTEM -RunLevel Highest -Settings $options -Description 'Restore the OptiCharge daily limit and check top-up eligibility.'
    $registered=$true
    $shell=New-Object -ComObject WScript.Shell
    foreach($path in $startup,$menu) {
        $lnk=$shell.CreateShortcut($path)
        $lnk.TargetPath=$ps
        $lnk.Arguments='-NoProfile -STA -WindowStyle Hidden -File "'+$root+'\OptiCharge.ps1"'
        if ($path -eq $startup) {$lnk.Arguments+=' -Tray'}
        $lnk.WorkingDirectory=$root
        $lnk.IconLocation="$root\OptiCharge.ico"
        $lnk.Save()
    }
    & $ps -NoProfile -NonInteractive -File "$root\Worker.ps1" -Action Save -Value $Limit
    if ($LASTEXITCODE -ne 0) {
        if (Test-Path "$root\last-error.txt") {throw (Get-Content "$root\last-error.txt" -Raw)}
        throw 'The driver could not set the limit.'
    }
    Start-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue
} catch {
    $reason=$_.Exception.Message
    if ($registered) {Unregister-ScheduledTask -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue}
    if ($created) {
        foreach($f in $startup,$menu) {if (Test-Path $f) {Remove-Item -LiteralPath $f -ErrorAction SilentlyContinue}}
        foreach($file in 'OptiCharge.ps1','OptiCharge.ico','Plan.ps1','Power.ps1','MyAsus.ps1','Monitor.ps1','opticharge-core.exe','Worker.ps1','Window.xaml','Remove.ps1','worker.lock','last-error.txt','plan.json.new') {
            Remove-Item -LiteralPath (Join-Path $root $file) -ErrorAction SilentlyContinue
        }
        try {[IO.Directory]::Delete($root,$false)} catch {}
    }
    Add-Type -AssemblyName PresentationFramework
    [void][Windows.MessageBox]::Show($reason,'OptiCharge setup')
    exit 1
}
