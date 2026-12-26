# SPDX-License-Identifier: GPL-3.0-only
# Bridge between the Windows state file and the shared Rust policy engine.
function Get-ChargeDecision {
    param($Plan,[string]$Action,[int]$Value,[long]$Now,[string]$Boot,
          $Power,[int]$Day=(Get-Random -Minimum 15 -Maximum 26))
    $engine=Join-Path $PSScriptRoot 'opticharge-core.exe'
    if (!(Test-Path $engine)) {throw 'Missing opticharge-core.exe. Build the Windows package first.'}
    if (!$Plan) {
        if ($Action -ne 'Save') {throw 'Save a daily limit first.'}
        $Plan=[pscustomobject]@{Base=60;Auto=$true;Due80=0L;Due100=0L;Boost=0;Expires=0L;Connected=$false
            Boot='';Last='No automatic checks yet.';Original=0;LastTarget=0;LastAC=$false;LastBoot='';LastWrite=0L}
    }
    $s=$Plan.PSObject.Copy()
    $level=[int]$Power.Level
    $ac=if ($null -eq $Power.AC) {-1} else {[int]$Power.AC}
    $bootCode=if (!$Boot) {-1} else {[int]($Boot -eq $s.Boot)}
    $params=@($Action.ToLowerInvariant(),$Value,$Now,$Day,$level,$ac,[int]$Power.Full,$bootCode,
        $s.Base,[int]$s.Auto,$s.Due80,$s.Due100,$s.Boost,$s.Expires,[int]$s.Connected)
    $line=& $engine @params 2>&1
    if ($LASTEXITCODE -ne 0) {throw "$line"}
    $step=$line | ConvertFrom-Json
    if ($step.target -notin (40..100)) {throw 'Unexpected policy output.'}
    $s.Base=$step.base; $s.Auto=$step.auto; $s.Due80=$step.due; $s.Due100=$step.full
    $s.Boost=$step.boost; $s.Expires=$step.expiry; $s.Connected=$step.connected
    $s.Boot=if ($s.Boost) {$Boot} else {''}
    if ($step.event) {
        $goal=[Math]::Abs([int]$step.event)
        $reason=if ($step.event -lt 0) {'skipped'} else {'started'}
        $s.Last=([DateTimeOffset]::FromUnixTimeSeconds($Now).LocalDateTime.ToString('dd MMM yyyy HH:mm'))+"  /  $goal% $reason at $level%."
    }
    $target=$step.target
    $ac=($ac -eq 1)
    $write=($Action -ne 'Check' -or $s.LastTarget -ne $target -or $s.LastBoot -ne $Boot -or
        ($ac -and !$s.LastAC) -or ($ac -and $Power.Charging -and $level -gt $target -and $Now-$s.LastWrite -ge 600))
    $s.LastAC=$ac
    [pscustomobject]@{ Plan=$s; Target=$target; Write=$write }
}

function New-ChargePlan {
    param([int]$Base,[long]$Now,[int]$Day=(Get-Random -Minimum 15 -Maximum 26))
    $p=[pscustomobject]@{Level=-1;AC=$null;Full=$false}
    (Get-ChargeDecision $null Save $Base $Now '' $p $Day).Plan
}
