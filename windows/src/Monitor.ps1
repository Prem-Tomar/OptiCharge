# Run by the installed Task Scheduler job. No arbitrary configuration paths.
$ErrorActionPreference='Stop'
$root=Join-Path $env:ProgramFiles 'OptiCharge'
if ($PSScriptRoot -ne $root) {throw 'Run only from the installed OptiCharge directory.'}
. "$root\MyAsus.ps1"
$file=Get-PreferencePath
$folder=Split-Path -Parent $file
$watch=$null
try {
    while (Test-Path -LiteralPath "$root\plan.json") {
        if (!$watch -and (Test-Path -LiteralPath $folder)) {
            try {
                $watch=[IO.FileSystemWatcher]::new($folder,'customization.ini')
                $watch.NotifyFilter=[IO.NotifyFilters]'FileName, LastWrite, Size'
            } catch { $watch=$null }
        }
        & "$root\Worker.ps1" -Action Check
        if (!$watch) {Start-Sleep -Seconds 60; continue}
        try {
            $eventResult=$watch.WaitForChanged([IO.WatcherChangeTypes]::All,60000)
            # Coalesce writes and allow the ASUS application to close its file.
            if (!$eventResult.TimedOut) { Start-Sleep -Milliseconds 1500 }
        } catch {
            $watch.Dispose()
            $watch=$null
            Start-Sleep -Seconds 5
        }
    }
} finally {
    if ($watch) {$watch.Dispose()}
}
