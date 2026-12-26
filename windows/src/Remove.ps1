$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationFramework
$root=Join-Path $env:ProgramFiles 'OptiCharge'
if (!(Test-Path "$root\Worker.ps1")) { [void][Windows.MessageBox]::Show('No installation found.','OptiCharge'); return }
$admin=([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (!$admin) {
    Start-Process -FilePath "$PSHOME\powershell.exe" -ArgumentList ('-NoProfile -File "'+$root+'\Remove.ps1"') -Verb RunAs -WindowStyle Hidden
    return
}
$task='OptiCharge Battery Check'
$answer=[Windows.MessageBox]::Show('Exit the tray icon first. Remove OptiCharge and request the original MyASUS setting (100% if unknown)?','OptiCharge','YesNo','Question')
if ($answer -ne 'Yes') {return}
try {
    if (Get-ScheduledTask -TaskName $task -ErrorAction SilentlyContinue) {
        $null=Disable-ScheduledTask -TaskName $task
        Stop-ScheduledTask -TaskName $task
    }
    & "$PSHOME\powershell.exe" -NoProfile -NonInteractive -File "$root\Worker.ps1" -Action Release
    if ($LASTEXITCODE -ne 0) {
        if ([Windows.MessageBox]::Show('Could not restore the original limit. Continue removal and set the desired limit in MyASUS yourself?','OptiCharge','YesNo','Warning') -ne 'Yes') {
            $null=Enable-ScheduledTask -TaskName $task
            return
        }
    }
    Unregister-ScheduledTask -TaskName $task -Confirm:$false -ErrorAction SilentlyContinue
    foreach ($folder in 'CommonStartup','CommonPrograms') {
        $file=Join-Path ([Environment]::GetFolderPath($folder)) 'OptiCharge.lnk'
        if (Test-Path $file) {Remove-Item -LiteralPath $file}
    }
    foreach ($file in 'OptiCharge.ps1','OptiCharge.ico','Plan.ps1','Power.ps1','MyAsus.ps1','Monitor.ps1','opticharge-core.exe','Worker.ps1','Window.xaml','Remove.ps1','worker.lock','plan.json','plan.json.new','plan.json.bak','last-error.txt') {
        $path=Join-Path $root $file
        if (Test-Path $path) {Remove-Item -LiteralPath $path}
    }
    [IO.Directory]::Delete($root,$false)
    [void][Windows.MessageBox]::Show('OptiCharge was removed.','OptiCharge')
} catch { [void][Windows.MessageBox]::Show($_.Exception.Message,'OptiCharge removal') }
