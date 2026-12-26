# Read just the ASUS charging preference and preserve the rest of the file byte-for-byte.
function Get-PreferencePath {
    Join-Path ([Environment]::GetFolderPath('CommonApplicationData')) 'ASUS\ASUS System Control Interface\AsusOptimization\customization.ini'
}

function Read-ChargePreference {
    param([byte[]]$Bytes)
    if ($Bytes.Length -gt 1MB) {throw 'Unexpected MyASUS configuration size.'}
    # Use a one-to-one mapping for ASCII-compatible files, including ANSI and UTF-8.
    $codec=[Text.Encoding]::GetEncoding(28591)
    $offset=0
    if ($Bytes.Length -ge 2 -and $Bytes[0] -eq 255 -and $Bytes[1] -eq 254) {
        $codec=[Text.UnicodeEncoding]::new($false,$true,$true); $offset=2
    } elseif ($Bytes.Length -ge 2 -and $Bytes[0] -eq 254 -and $Bytes[1] -eq 255) {
        $codec=[Text.UnicodeEncoding]::new($true,$true,$true); $offset=2
    } elseif ($Bytes.Length -ge 3 -and $Bytes[0] -eq 239 -and $Bytes[1] -eq 187 -and $Bytes[2] -eq 191) {
        $offset=3
    }
    $text=$codec.GetString($Bytes,$offset,$Bytes.Length-$offset)
    if ($text.Contains([char]0)) {throw 'Unsupported MyASUS configuration encoding.'}
    $headers=[regex]::Matches($text,'(?im)^[ \t]*\[BatteryHealthCharging\][ \t]*\r?$')
    if ($headers.Count -ne 1) { throw 'The MyASUS battery section is missing or ambiguous.' }
    $start=$headers[0].Index+$headers[0].Length
    $part=$text.Substring($start)
    $end=[regex]::Match($part,'(?m)^[ \t]*\[')
    if ($end.Success) {$part=$part.Substring(0,$end.Index)}
    $keys=[regex]::Matches($part,'(?im)^[ \t]*value[ \t]*=[ \t]*([^\r\n]*)')
    if ($keys.Count -ne 1) {throw 'Expected one MyASUS battery value.'}
    $field=$keys[0].Groups[1]
    $number=[regex]::Match($field.Value,'^([0-9]{1,3})[ \t]*(?:[;#].*)?$')
    if (!$number.Success -or [int]$number.Groups[1].Value -notin (40..100)) {
        throw 'Unrecognized MyASUS charging value. No changes made.'
    }
    $digits=$number.Groups[1].Value
    $at=$offset+$codec.GetByteCount($text.Substring(0,$start+$field.Index))
    [pscustomobject]@{Value=[int]$digits; Start=$at; Count=$codec.GetByteCount($digits); Codec=$codec}
}

function Get-MyAsusCeiling {
    $file=Get-PreferencePath
    if (![IO.File]::Exists($file)) {return 0}
    try {return (Read-ChargePreference ([IO.File]::ReadAllBytes($file))).Value}
    catch {return 0}
}

function Set-ChargePreference {
    param([string]$File,[ValidateRange(40,100)][int]$Target,[int]$Expected)
    $item=Get-Item -LiteralPath $File -Force -ErrorAction Stop
    if ($item.Length -gt 1MB) {throw 'Unexpected MyASUS configuration size.'}
    for ($node=$item; $node; $node=if ($node -is [IO.FileInfo]) {$node.Directory} else {$node.Parent}) {
        if ($node.Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Refusing to change a redirected MyASUS file.'}
    }
    $temp=[IO.Path]::Combine($item.DirectoryName,([IO.Path]::GetRandomFileName()))
    $created=$false
    $src=[IO.File]::Open($File,'Open','Read',([IO.FileShare]::Read -bor [IO.FileShare]::Delete))
    try {
        $inputBytes=[byte[]]::new($src.Length)
        if ($src.Read($inputBytes,0,$inputBytes.Length) -ne $inputBytes.Length) {throw 'MyASUS settings are busy.'}
        $info=Read-ChargePreference $inputBytes
        if ($info.Value -eq $Target) {return $false}
        if ($info.Value -ne $Expected) {throw 'MyASUS changed during the update. Will retry.'}
        $replacement=$info.Codec.GetBytes([string]$Target)
        $tail=$info.Start+$info.Count
        $stream=[IO.File]::Open($temp,'CreateNew','Write','None')
        $created=$true
        try {
            $stream.Write($inputBytes,0,$info.Start)
            $stream.Write($replacement,0,$replacement.Length)
            $stream.Write($inputBytes,$tail,$inputBytes.Length-$tail)
            $stream.Flush($true)
        } finally {$stream.Dispose()}
        if ([Convert]::ToBase64String($inputBytes) -cne [Convert]::ToBase64String([IO.File]::ReadAllBytes($File))) {
            throw 'The MyASUS configuration changed during the update.'
        }
        [IO.File]::Replace($temp,$File,[System.Management.Automation.Language.NullString]::Value)
        $created=$false
    } finally {
        $src.Dispose()
        if ($created) {[IO.File]::Delete($temp)}
    }
    return $true
}

function Test-ChargeCapability([uint32]$Code) {
    # Bit 16 advertises presence. Other flags vary by BIOS.
    return (($Code -band 0x10000) -ne 0 -and $Code -ne [uint32]::MaxValue)
}
