param([switch]$Tray,[switch]$TestUI)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName PresentationFramework,PresentationCore,WindowsBase,System.Windows.Forms,System.Drawing
. "$PSScriptRoot\Power.ps1"
$baseDir=Join-Path $env:ProgramFiles 'OptiCharge'
$exe=Join-Path $PSHOME 'powershell.exe'
$installed=Test-Path -LiteralPath "$baseDir\Worker.ps1"
$model=Get-LocalModel
$available=$false
try { $available=$model.Asus -and [bool](Get-CimClass -Namespace root/wmi -ClassName AsusAtkWmi_WMNB -ErrorAction Stop) } catch {}
$ui=[Windows.Markup.XamlReader]::Parse([IO.File]::ReadAllText("$PSScriptRoot\Window.xaml"))
$ui.MaxHeight=[Math]::Min(770,[Windows.SystemParameters]::WorkArea.Height-12)
$v=@{}
foreach($name in 'Level','Status','Limit','Health','FillBar','Meter','Range','Chosen','Dates','Pause','Eighty','FullNow','Return','Note','Apply','Details') {
    $v[$name]=$ui.FindName($name)
    if(!$v[$name]) {throw "Missing control $name"}
}
$ico=New-Object System.Drawing.Icon("$PSScriptRoot\OptiCharge.ico")
$ui.Icon=[Windows.Interop.Imaging]::CreateBitmapSourceFromHIcon($ico.Handle,[Windows.Int32Rect]::Empty,[Windows.Media.Imaging.BitmapSizeOptions]::FromEmptyOptions())
$notify=New-Object System.Windows.Forms.NotifyIcon
$notify.Icon=$ico
$menu=New-Object System.Windows.Forms.ContextMenuStrip
$title=$menu.Items.Add('OptiCharge')
$title.Enabled=$false
$next=$menu.Items.Add('Schedule')
$next.Enabled=$false
[void]$menu.Items.Add((New-Object System.Windows.Forms.ToolStripSeparator))
$fullButton=$menu.Items.Add('Charge to full now')
$onceButton=$menu.Items.Add('Charge to 80% once')
$dailyButton=$menu.Items.Add('Return to daily limit')
[void]$menu.Items.Add((New-Object System.Windows.Forms.ToolStripSeparator))
$openButton=$menu.Items.Add('Open OptiCharge')
$quitButton=$menu.Items.Add('Exit tray')
$notify.ContextMenuStrip=$menu
$script:quitting=$false
$script:current=$null
$script:original=$null
$script:busy=$false
function Show-App {
    $ui.Show()
    $ui.WindowState='Normal'
    [void]$ui.Activate()
}
function Format-When([long]$Timestamp) {
    [DateTimeOffset]::FromUnixTimeSeconds($Timestamp).LocalDateTime.ToString('dd MMM yyyy')
}
function Show-Status {
    $script:battery=Get-BatteryReading
    $r=$script:battery
    $script:vendor=Get-MyAsusCeiling
    $script:current=Get-SavedPlan "$baseDir\plan.json"
    $s=$script:current
    $text=if ($r.Level -lt 0) {'--'} else {"$($r.Level)%"}
    $v.Level.Text=$text
    $v.Meter.UpdateLayout()
    $v.FillBar.Width=[Math]::Max(0,$v.Meter.ActualWidth*$r.Level/100)
    $v.Status.Text=if ($null -eq $r.AC) {'Power unknown'} elseif (!$r.AC) {'On battery'} elseif ($r.Charging) {'Charging'} else {'Plugged in'}
    $v.Health.Text="Est. health   $($r.Health)"
    $v.Limit.Text=if ($s) {"Requested limit   $($s.LastTarget)%"} elseif ($script:vendor) {"MyASUS setting   $($script:vendor)%"} else {'No saved limit'}
    if ($script:original -ne $s.Base) {
        $script:original=$s.Base
        $v.Range.Value=if ($s) {[int]$s.Base} else {60}
    }
    $v.Chosen.Text="$([int]$v.Range.Value)%"
    $v.Dates.Text=if (!$s) {'80% on day 15-25    /    100% on day 45'}
        elseif (!$s.Auto) {'Paused'}
        elseif ($s.Base -ge 100) {'Daily limit already at 100%'}
        elseif ($s.Due80 -lt $s.Due100 -and $s.Base -lt 80) {"80%   $(Format-When $s.Due80)     /     100%   $(Format-When $s.Due100)"}
        else {"100%   $(Format-When $s.Due100)"}
    $canSave=$available -and $r.Level -ge 0 -and !$script:busy
    $ready=$canSave -and [bool]$s
    $v.Apply.IsEnabled=$canSave
    $v.Apply.Content=if ($installed) {'Save daily limit'} else {'Install and save'}
    $v.Pause.IsEnabled=$ready
    $v.Pause.Content=if ($s -and !$s.Auto) {'Resume'} else {'Pause'}
    $v.FullNow.IsEnabled=$ready -and $r.Level -lt 100 -and $s.Base -lt 100 -and $s.Boost -ne 100
    $v.Eighty.IsEnabled=$ready -and $r.Level -lt 80 -and $s.Base -lt 80 -and $s.Boost -ne 80
    $v.Return.Visibility=if ($s.Boost) {'Visible'} else {'Collapsed'}
    $v.Return.IsEnabled=$ready -and [bool]$s.Boost
    $v.Note.Text=if (!$available) {'Monitoring only. No compatible ASUS System Control Interface detected.'}
        elseif ($r.Level -lt 0) {'Windows cannot read the battery.'}
        elseif (Test-Path -LiteralPath "$baseDir\last-error.txt") {Get-Content "$baseDir\last-error.txt" -Raw}
        elseif (!$s) {'Preview only. Install to keep the MyASUS battery setting in sync with your active limit.'}
        elseif (!$script:vendor) {'MyASUS sync unavailable. Check the ASUS battery settings in Diagnostics.'}
        elseif ($script:vendor -ne $s.LastTarget) {"MyASUS changed to $($script:vendor)%. Waiting for OptiCharge to restore $($s.LastTarget)%."}
        elseif ($s.Boost) {"Temporary target $($s.Boost)%. Returns to $($s.Base)% at the target, on unplug or restart."}
        else {"MyASUS is synced at $($script:vendor)%. A lower limit will not drain your battery."}
    $title.Text="OptiCharge   $text   /   $($v.Limit.Text)"
    $next.Text=$v.Dates.Text
    $notify.Text="OptiCharge  $text  /  $($v.Limit.Text)"
    $fullButton.Enabled=$v.FullNow.IsEnabled
    $onceButton.Enabled=$v.Eighty.IsEnabled
    $dailyButton.Enabled=$v.Return.IsEnabled
}
function Request-Action([string]$Mode,[int]$Amount=0) {
    if ($TestUI -or $script:busy) {return}
    $script:busy=$true
    try {
        $file="$baseDir\Worker.ps1"
        $argsText="-Action $Mode -Value $Amount"
        if (!$installed) {
            if ($Mode -ne 'Save') {return}
            $question="Install OptiCharge for this PC and request $Amount%? OptiCharge will keep the MyASUS battery limit in sync, including during temporary top-ups. It adds a tray icon at sign-in and a background monitor at startup. Removal restores the original setting."
            if ([Windows.MessageBox]::Show($question,'OptiCharge','YesNo','Question') -ne 'Yes') {return}
            $file="$PSScriptRoot\Setup.ps1"
            $argsText="-Limit $Amount"
        }
        $process=Start-Process -FilePath $exe -ArgumentList ('-NoProfile -NonInteractive -File "'+$file+'" '+$argsText) -Verb RunAs -WindowStyle Hidden -PassThru -Wait
        $script:installed=Test-Path -LiteralPath "$baseDir\Worker.ps1"
        if ($process.ExitCode -ne 0) {
            $msg=if (Test-Path "$baseDir\last-error.txt") {Get-Content "$baseDir\last-error.txt" -Raw} else {'Windows could not finish the request. Check ASUS driver support and administrator access.'}
            [void][Windows.MessageBox]::Show($msg,'OptiCharge')
        }
    } catch { [void][Windows.MessageBox]::Show($_.Exception.Message,'OptiCharge') }
    finally {$script:busy=$false; Show-Status}
}
$v.Range.Add_ValueChanged({$v.Chosen.Text="$([int]$v.Range.Value)%"})
$v.Meter.Add_SizeChanged({$v.FillBar.Width=[Math]::Max(0,$v.Meter.ActualWidth*$script:battery.Level/100)})
$v.Details.Add_Click({
    $r=$script:battery
    $cap=if ($r.Design -gt 0) {('{0:N1} Wh full / {1:N1} Wh design' -f ($r.Capacity/1000),($r.Design/1000))} else {'Capacity unavailable'}
    $last=if ($script:current) {$script:current.Last} else {'No saved plan.'}
    $oem=if ($script:vendor) {"$($script:vendor)%"} else {'Unknown'}
    $msg="$($model.Name)$([Environment]::NewLine)$cap$([Environment]::NewLine)MyASUS setting   $oem"
    $msg+=[Environment]::NewLine+[Environment]::NewLine+$last+[Environment]::NewLine+[Environment]::NewLine+'Health compares reported full and design capacities. Over 100% is possible. The requested limit is not a verified hardware reading.'
    [void][Windows.MessageBox]::Show($msg,'OptiCharge diagnostics')
})
$v.Apply.Add_Click({ Request-Action Save ([int]$v.Range.Value) })
$v.Pause.Add_Click({ if ($script:current.Auto) {Request-Action Pause} else {Request-Action Resume} })
$v.FullNow.Add_Click({Request-Action Once 100})
$v.Eighty.Add_Click({Request-Action Once 80})
$v.Return.Add_Click({Request-Action Cancel})
$fullButton.Add_Click({Request-Action Once 100})
$onceButton.Add_Click({Request-Action Once 80})
$dailyButton.Add_Click({Request-Action Cancel})
$openButton.Add_Click({Show-App})
$notify.Add_DoubleClick({Show-App})
$quitButton.Add_Click({$script:quitting=$true; $ui.Close(); [Windows.Threading.Dispatcher]::CurrentDispatcher.InvokeShutdown()})
$ui.Add_Closing({param($sender,$eventArgs)
    if (!$script:quitting -and $script:installed) {$eventArgs.Cancel=$true; $ui.Hide()}
    else {[Windows.Threading.Dispatcher]::CurrentDispatcher.InvokeShutdown()}
})
$timer=New-Object Windows.Threading.DispatcherTimer
$timer.Interval=[TimeSpan]::FromSeconds(15)
$timer.Add_Tick({try {Show-Status} catch {$v.Note.Text=$_.Exception.Message}})
try {
    Show-Status
    if ($TestUI) {
        $view=$ui.Content
        $ui.Content=$null
        $view.Background=$ui.Background
        $view.Foreground=$ui.Foreground
        $view.FontFamily=$ui.FontFamily
        $view.FontSize=$ui.FontSize
        $view.Resources=$ui.Resources
        $view.Measure([Windows.Size]::new(510,760))
        $view.Arrange([Windows.Rect]::new(0,0,510,$view.DesiredSize.Height))
        $view.UpdateLayout()
        $out=Join-Path (Get-Location).Path 'window.png'
        $bmp=[Windows.Media.Imaging.RenderTargetBitmap]::new([int]$view.ActualWidth,[int]$view.ActualHeight,96,96,[Windows.Media.PixelFormats]::Pbgra32)
        $bmp.Render($view)
        $png=New-Object Windows.Media.Imaging.PngBitmapEncoder
        $png.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bmp))
        $stream=[IO.File]::Create($out)
        try {$png.Save($stream)} finally {$stream.Dispose()}
        $v.Range.Value=73
        if ($v.Chosen.Text -ne '73%' -or $fullButton.Text -ne 'Charge to full now') {throw 'UI check failed.'}
        Write-Output "UI verified. $($title.Text) / $($v.Health.Text) / $($v.Note.Text)"
        return
    }
    $notify.Visible=$true
    $timer.Start()
    if (!$Tray) {Show-App}
    [Windows.Threading.Dispatcher]::Run()
} finally { $timer.Stop(); $notify.Dispose(); $menu.Dispose(); $ico.Dispose() }
