# Pure tests. Never load the charging worker or access firmware.
$ErrorActionPreference='Stop'
$module=Join-Path $PSScriptRoot '..\Plan.ps1'
if (!(Test-Path $module)) {$module=Join-Path $PSScriptRoot '..\src\Plan.ps1'}
. $module
$script:count=0
function Expect($a,$b,[string]$reason) {
    if ($a -ne $b) {throw "$reason - got [$a], expected [$b]"}
    $script:count++
}
function Check-At($s,$t,$level=60,$ac=$true,$boot='one') {
    $r=[pscustomobject]@{Level=$level; AC=$ac; Full=($level -eq 100); Charging=$false}
    Get-ChargeDecision $s Check 0 $t $boot $r 16
}
$now=1800000000L
$p=[pscustomobject]@{Level=94;AC=$true;Full=$false;Charging=$false}
foreach ($day in 15..25) {
    $s=New-ChargePlan 60 $now $day
    Expect $s.Due80 ($now+86400L*$day) 'Random date'
    Expect $s.Due100 ($now+45*86400L) 'Full check'
    Expect (Check-At $s ($s.Due80-1)).Target 60 'Not due'
    foreach ($level in -1,0,49,50,51,60,69,70,71,78,97,100) {
        $ok=($level -ge 50 -and $level -le 70)
        $first=Check-At $s $s.Due80 $level
        $second=Check-At $s $s.Due100 $level
        Expect $first.Target $(if ($ok) {80} else {60}) '80 boundary'
        Expect $second.Target $(if ($ok) {100} else {60}) '100 boundary'
        Expect $first.Plan.Due80 $s.Due100 'Consume first'
        Expect $second.Plan.Due100 ($s.Due100+45*86400L) 'Next calendar check'
        if (!$ok) {
            Expect (Check-At $first.Plan ($s.Due80+180)).Target 60 'No second attempt for 80%'
            Expect (Check-At $second.Plan ($s.Due100+180)).Target 60 'No second attempt for 100%'
        }
    }
    $lost=Check-At $s $s.Due100 60 $false
    Expect $lost.Target 60 'Unplugged skipped'
    Expect (Check-At $lost.Plan ($s.Due100+300)).Target 60 'Plug-in does not retry'
    $late=Check-At $s ($s.Due100+128*86400L)
    Expect $late.Target 100 'Overdue higher target'
    Expect $late.Plan.Due100 ($s.Due100+173*86400L) 'Late cycle anchored at check'
    $active=(Check-At $s $s.Due100).Plan
    Expect (Check-At $active ($s.Due100+120) 99).Target 100 'Still charging'
    Expect (Check-At $active ($s.Due100+120) 100).Target 60 'Target reached'
    Expect (Check-At $active ($s.Due100+120) 73 $false).Target 60 'Unplugged'
    Expect (Check-At $active ($s.Due100+120) 73 $true new).Target 60 'Restart'
    Expect (Check-At $active ($s.Due100+43200)).Target 60 'Timeout'
    $paused=(Get-ChargeDecision $s Pause 0 $now one $p).Plan
    Expect (Check-At $paused $s.Due100).Target 60 'Paused'
    Expect (Get-ChargeDecision $paused Resume 0 $now one $p).Plan.Auto $true 'Resumed'
}
$manual=Get-ChargeDecision $s Once 100 $now one $p
Expect $manual.Target 100 'Manual 100 outside range'
Expect $manual.Plan.Due100 $s.Due100 'Manual leaves calendar unchanged'
Expect (Get-ChargeDecision $manual.Plan Cancel 0 $now one $p).Target 60 'Cancel'
$p.Level=30; $p.AC=$false
$pending=Get-ChargeDecision $s Once 80 $now one $p
Expect (Check-At $pending.Plan ($now+100) 31 $false).Target 80 'Wait for adapter'
$attached=Check-At $pending.Plan ($now+200) 31
Expect $attached.Plan.Connected $true 'Remember connection'
Expect (Check-At $attached.Plan ($now+300) 33 $false).Target 60 'Return after unplug'
foreach($v in 40..100) {
    $new=Get-ChargeDecision $null Save $v $now one $p
    Expect $new.Target $v 'Slider position'
}
foreach ($bad in -1,0,39,101,1000) {
    $failed=$false
    try { $null=Get-ChargeDecision $s Save $bad $now one $p } catch { $failed=$true }
    Expect $failed $true 'Invalid ceiling'
}
$s.LastBoot='one'; $s.LastTarget=60; $s.LastAC=$true
Expect (Check-At $s $now).Write $false 'Do not repeatedly write firmware'
Expect (Check-At $s $now 60 $true new).Write $true 'Restore after restart'
$restored=($s|ConvertTo-Json|ConvertFrom-Json)
Expect (Check-At $restored $s.Due100 64).Target 100 'JSON round trip'
Write-Output "$script:count scheduling assertions passed."
