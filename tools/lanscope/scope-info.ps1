# Gathers information on oscilloscopes (and other SCPI instruments) on the LAN into one
# text file, for writing a driver. It only asks questions, except with -Signal, which
# changes settings and puts them back.
# See README.md next to this file. For Windows PowerShell 5.1 and PowerShell 7.
# Keep this file ASCII: Windows PowerShell reads it as the system's code page.
#
#   powershell -ExecutionPolicy Bypass -File .\scope-info.ps1 [options] [address...]
param(
    [Parameter(Position = 0, ValueFromRemainingArguments = $true)]
    [string[]]$Address = @(),
    [string]$Ownoscope = '',
    [string]$Out = '',
    [switch]$Sweep,
    [switch]$Waveform,
    [switch]$Signal,
    [switch]$All
)

$ScriptVersion = 4
$ErrorActionPreference = 'Continue'

if (-not $Ownoscope) {
    $candidates = @('.\ownoscope.exe')
    if ($PSScriptRoot) {
        $candidates += (Join-Path $PSScriptRoot 'ownoscope.exe')
        $candidates += (Join-Path $PSScriptRoot '..\..\target\release\ownoscope.exe')
    }
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { $Ownoscope = $candidate; break }
    }
    if (-not $Ownoscope) {
        $onPath = Get-Command ownoscope -CommandType Application -ErrorAction SilentlyContinue
        if ($onPath) { $Ownoscope = @($onPath)[0].Source }
    }
}
if ($Ownoscope) { $Ownoscope = (Resolve-Path -LiteralPath $Ownoscope).Path }
if (-not $Out) { $Out = 'scope-info-{0:yyyyMMdd-HHmmss}.txt' -f (Get-Date) }
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)

$report = New-Object System.Collections.Generic.List[string]
function Save-Report { [IO.File]::WriteAllLines($Out, $report) }
function Add-Line([string]$Text = '') { $report.Add($Text) }
function Add-Section([string]$Title) { Add-Line; Add-Line "== $Title =="; Write-Host "... $Title"; Save-Report }
function Add-Sub([string]$Title) { Add-Line; Add-Line "[$Title]" }
# Text of an instrument or program, indented and without control characters.
function Format-Clean([string]$Text) { $Text -replace "[^\x20-\x7E\t]", '.' }
function Add-Indented([string]$Text) {
    foreach ($line in ($Text.TrimEnd() -split "\r?\n")) { Add-Line ('    ' + (Format-Clean $line)) }
}

# Run ownoscope and give what it said. It is a window program, so its output is only
# waited for and caught when redirected like this.
function Invoke-Ownoscope([string[]]$Arguments) {
    $start = New-Object System.Diagnostics.ProcessStartInfo
    $start.FileName = $Ownoscope
    $start.Arguments = (($Arguments | ForEach-Object { '"' + $_ + '"' }) -join ' ')
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $start.StandardOutputEncoding = [Text.Encoding]::UTF8
    $start.StandardErrorEncoding = [Text.Encoding]::UTF8
    try { $process = [Diagnostics.Process]::Start($start) }
    catch { return @{ Text = "could not start: $($_.Exception.Message)"; Code = -1 } }
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()
    if (-not $process.WaitForExit(60000)) { $process.Kill(); $process.WaitForExit() }
    $text = $stdout.Result + $stderr.Result
    # The arrow between a question and its answer, in ASCII.
    $text = $text.Replace([string][char]0x2192, '->').Replace([string][char]0x2026, '...')
    return @{ Text = $text; Code = $process.ExitCode }
}

function Add-Ownoscope([string[]]$Arguments) {
    Add-Line ('$ ownoscope ' + ($Arguments -join ' '))
    $result = Invoke-Ownoscope $Arguments
    Add-Indented $result.Text
    if ($result.Code -ne 0) { Add-Line "    (exit status $($result.Code))" }
    return $result.Text
}

function Connect-Port([string]$HostName, [int]$Port, [int]$Milliseconds = 2000) {
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $task = $client.ConnectAsync($HostName, $Port)
        if ($task.Wait($Milliseconds) -and $client.Connected) { return $client }
    } catch { }
    $client.Close()
    return $null
}

function Test-Port([string]$HostName, [int]$Port) {
    $client = Connect-Port $HostName $Port
    if ($client) { $client.Close(); return $true }
    return $false
}

# The raw socket of the instrument at hand; makers use different ports.
$rawport = 5025
$rawPorts = 5025, 5555, 4000, 3000

# One question on the raw socket: the bytes of the answer. A line ends a text answer;
# a block ends when nothing more has come for two seconds.
function Read-Answer([string]$HostName, [string]$Question, [bool]$Block, [int]$Seconds) {
    $client = Connect-Port $HostName $script:rawport
    if (-not $client) { return ,([byte[]]@()) }
    $got = New-Object System.IO.MemoryStream
    try {
        $stream = $client.GetStream()
        $bytes = [Text.Encoding]::ASCII.GetBytes($Question + "`n")
        $stream.Write($bytes, 0, $bytes.Length)
        $stream.ReadTimeout = $(if ($Block) { 2000 } else { 4000 })
        $buffer = New-Object byte[] 65536
        $until = (Get-Date).AddSeconds($Seconds)
        while ((Get-Date) -lt $until) {
            $count = $stream.Read($buffer, 0, $buffer.Length)
            if ($count -le 0) { break }
            $got.Write($buffer, 0, $count)
            if (-not $Block -and [Array]::IndexOf($buffer, [byte]10, 0, $count) -ge 0) { break }
        }
    } catch {
        # A read timed out: what has come is the answer.
    } finally {
        $client.Close()
    }
    return ,($got.ToArray())
}

function Get-Text([string]$HostName, [string]$Question) {
    $answer = Read-Answer $HostName $Question $false 6
    return (Format-Clean ([Text.Encoding]::ASCII.GetString($answer).Trim()))
}

function Add-Block([string]$HostName, [string]$Question, [int]$Seconds, [int]$Shown) {
    $answer = Read-Answer $HostName $Question $true $Seconds
    Add-Line "$Question -> $($answer.Length) bytes"
    if ($answer.Length -eq 0) { return }
    $head = [Math]::Min(64, $answer.Length)
    Add-Line ('    start as text: ' + (Format-Clean ([Text.Encoding]::ASCII.GetString($answer, 0, $head))))
    $end = [Math]::Min($Shown, $answer.Length)
    for ($at = 0; $at -lt $end; $at += 16) {
        $last = [Math]::Min($at + 16, $end) - 1
        Add-Line ('    ' + (($answer[$at..$last] | ForEach-Object { $_.ToString('x2') }) -join ' '))
    }
}

# Queries of each maker's command set (a model knows part of them): the text ones, the
# binary ones, and those that fetch samples (-Waveform).
$questionsFor = [ordered]@{
    siglent = @('CHDR?', 'SAST?', 'TDIV?', 'TRDL?', 'SARA?', 'MSIZ?', 'TRMD?', 'TRSE?', 'ACQW?',
        'BWL?', 'WFSU?', 'C1:TRA?', 'C2:TRA?', 'C3:TRA?', 'C4:TRA?', 'C1:VDIV?',
        'C1:OFST?', 'C1:CPL?', 'C1:ATTN?', 'C1:INVS?', 'C1:UNIT?', 'C1:SKEW?',
        'C2:VDIV?', 'C2:OFST?', 'C2:CPL?', 'C1:TRLV?', 'C1:TRCP?', 'C1:TRSL?',
        'SANU? C1', ':TIMebase:SCALe?', ':TIMebase:DELay?', ':ACQuire:SRATe?',
        ':ACQuire:MDEPth?', ':ACQuire:POINts?', ':ACQuire:TYPE?',
        ':TRIGger:STATus?', ':TRIGger:MODE?', ':TRIGger:TYPE?',
        ':TRIGger:EDGE:SOURce?', ':TRIGger:EDGE:LEVel?', ':TRIGger:EDGE:SLOPe?',
        ':CHANnel1:SWITch?', ':CHANnel1:SCALe?', ':CHANnel1:OFFSet?',
        ':CHANnel1:COUPling?', ':CHANnel1:PROBe?', ':CHANnel1:BWLimit?',
        ':CHANnel2:SWITch?', ':CHANnel2:SCALe?', ':WAVeform:SOURce?',
        ':WAVeform:STARt?', ':WAVeform:POINt?', ':WAVeform:MAXPoint?',
        ':WAVeform:INTerval?', ':WAVeform:WIDTh?' )
    rigol = @(':CHANnel1:DISPlay?', ':CHANnel1:SCALe?', ':CHANnel1:OFFSet?',
        ':CHANnel1:COUPling?', ':CHANnel1:PROBe?', ':CHANnel1:BWLimit?',
        ':CHANnel2:DISPlay?', ':CHANnel3:DISPlay?', ':CHANnel4:DISPlay?',
        ':TIMebase:MAIN:SCALe?', ':TIMebase:MAIN:OFFSet?', ':ACQuire:SRATe?',
        ':ACQuire:MDEPth?', ':ACQuire:TYPE?', ':TRIGger:STATus?', ':TRIGger:SWEep?',
        ':TRIGger:MODE?', ':TRIGger:EDGe:SOURce?', ':TRIGger:EDGe:LEVel?',
        ':TRIGger:EDGe:SLOPe?', ':WAVeform:SOURce?', ':WAVeform:MODE?',
        ':WAVeform:FORMat?', ':WAVeform:POINts?', ':WAVeform:PREamble?',
        ':WAVeform:STARt?', ':WAVeform:STOP?', ':CHANnel1:UNITs?', ':CHANnel1:VERNier?',
        ':TIMebase:MODE?', ':TIMebase:DELay:ENABle?', ':TRIGger:COUPling?',
        ':TRIGger:HOLDoff?', ':TRIGger:NREJect?', ':FUNCtion:WRECord:ENABle?' )
    keysight = @(':CHANnel1:DISPlay?', ':CHANnel1:SCALe?', ':CHANnel1:OFFSet?',
        ':CHANnel1:COUPling?', ':CHANnel1:PROBe?', ':CHANnel2:DISPlay?',
        ':CHANnel3:DISPlay?', ':CHANnel4:DISPlay?', ':TIMebase:SCALe?',
        ':TIMebase:POSition?', ':ACQuire:SRATe?', ':ACQuire:POINts?',
        ':ACQuire:TYPE?', ':TRIGger:MODE?', ':TRIGger:SWEep?',
        ':TRIGger:EDGE:SOURce?', ':TRIGger:EDGE:LEVel?', ':TRIGger:EDGE:SLOPe?',
        ':OPERegister:CONDition?', ':WAVeform:SOURce?', ':WAVeform:FORMat?',
        ':WAVeform:POINts?', ':WAVeform:PREamble?' )
    tektronix = @('HEADer?', 'SELect:CH1?', 'CH1:SCAle?', 'CH1:OFFSet?', 'CH1:POSition?',
        'CH1:COUPling?', 'CH1:PRObe:GAIN?', 'SELect:CH2?', 'HORizontal:SCAle?',
        'HORizontal:POSition?', 'HORizontal:RECOrdlength?',
        'HORizontal:SAMPLERate?', 'ACQuire:STATE?', 'ACQuire:MODe?',
        'ACQuire:STOPAfter?', 'TRIGger:STATE?', 'TRIGger:A:MODe?',
        'TRIGger:A:EDGE:SOUrce?', 'TRIGger:A:LEVel?', 'DATa:SOUrce?', 'DATa:ENCdg?',
        'WFMOutpre?', 'WFMPre?' )
    rohde = @('CHANnel1:STATe?', 'CHANnel1:SCALe?', 'CHANnel1:OFFSet?', 'CHANnel1:POSition?',
        'CHANnel1:COUPling?', 'CHANnel2:STATe?', 'TIMebase:SCALe?',
        'ACQuire:POINts?', 'ACQuire:SRATe?', 'ACQuire:STATe?', 'TRIGger:A:MODE?',
        'TRIGger:A:SOURce?', 'TRIGger:A:LEVel1?', 'FORMat:DATA?',
        'CHANnel1:DATA:HEADer?', 'TIMebase:POSition?', 'TIMebase:REFerence?',
        'TIMebase:ZOOM:STATe?', 'TIMebase:ROLL:ENABle?', 'PROBe1:SETup:TYPE?',
        'PROBe1:SETup:ATTenuation?', 'PROBe1:SETup:ATTenuation:MANual?',
        'CHANnel1:POLarity?', 'CHANnel1:TYPE?', 'CHANnel1:ARIThmetics?',
        'ACQuire:PEAKdetect?', 'ACQuire:HRESolution?', 'ACQuire:SEGMented:STATe?',
        'CHANnel1:DATA:POINts?', 'CHANnel1:DATA:YINCrement?', 'CHANnel1:DATA:YORigin?',
        'SYSTem:ERRor?' )
    lecroy = @('CHDR?', 'SAST?', 'TDIV?', 'TRDL?', 'SARA?', 'MSIZ?', 'TRMD?', 'TRSE?', 'ACQW?',
        'BWL?', 'WFSU?', 'C1:TRA?', 'C2:TRA?', 'C3:TRA?', 'C4:TRA?', 'C1:VDIV?',
        'C1:OFST?', 'C1:CPL?', 'C1:ATTN?', 'C1:INVS?', 'C1:UNIT?', 'C1:SKEW?',
        'C2:VDIV?', 'C2:OFST?', 'C2:CPL?', 'C1:TRLV?', 'C1:TRCP?', 'C1:TRSL?',
        'SANU? C1' )
    unknown = @(':CHANnel1:SCALe?', 'CH1:SCAle?', ':CH1:SCALe?', 'C1:VDIV?', ':TIMebase:SCALe?',
        ':TIMebase:MAIN:SCALe?', 'HORizontal:SCAle?', ':HORizontal:SCALe?', 'TDIV?',
        ':ACQuire:SRATe?', ':TRIGger:STATus?', ':WAVeform:PREamble?' )
}
$blocksFor = @{
    siglent = @{ Always = @('C1:WF? DESC', ':WAVeform:PREamble?'); Samples = @('C1:WF? DAT2', ':WAVeform:DATA?') }
    rigol = @{ Always = @(); Samples = @(':WAVeform:DATA?') }
    keysight = @{ Always = @(); Samples = @(':WAVeform:DATA?') }
    tektronix = @{ Always = @(); Samples = @('CURVe?') }
    rohde = @{ Always = @(); Samples = @('CHANnel1:DATA?') }
    lecroy = @{ Always = @('C1:WF? DESC'); Samples = @('C1:WF? DAT1') }
    unknown = @{ Always = @(); Samples = @() }
}

function Get-Family([string]$Idn) {
    $maker = ($Idn -split ',')[0]
    if ($maker -match 'siglent') { return 'siglent' }
    if ($maker -match 'rigol') { return 'rigol' }
    if ($maker -match 'keysight|agilent') { return 'keysight' }
    if ($maker -match 'tektronix') { return 'tektronix' }
    if ($maker -match 'rohde|hameg') { return 'rohde' }
    if ($maker -match 'lecroy') { return 'lecroy' }
    return 'unknown'
}

# --- The second round (-Signal) ----------------------------------------------------
# The only part that sets anything. A setting is changed only after its value was
# read, and every changed one is put back at the end, also after Ctrl-C.
$saved = [ordered]@{}
$script:runAgain = ''
$script:round = ''
$target = ''

function Add-Said([string]$Question) {
    $answer = Get-Text $target $Question
    Add-Line "$Question -> $(if ($answer) { $answer } else { '(no answer)' })"
}

# A command that is not a question; waited for with *OPC? on the same connection.
function Invoke-Command2([string]$Command) {
    Add-Line "> $Command"
    $null = Read-Answer $target "$Command`n*OPC?" $false 8
    Start-Sleep -Milliseconds 300
    # A DS1104Z did not answer this after a trigger level off the screen, and a question
    # without an answer can leave its LAN port dead until it is switched off.
    if ($script:round -eq 'rigol') { return }
    foreach ($n in 1..8) {
        $answer = Get-Text $target 'SYSTem:ERRor?'
        if (-not $answer -or $answer -match '^\+?0') { break }
        Add-Line "    error: $answer"
    }
}

function Set-Value([string]$Header, [string]$Value) {
    if (-not $saved.Contains($Header)) {
        $original = Get-Text $target "${Header}?"
        Add-Line "was: ${Header}? -> $(if ($original) { $original } else { '(no answer)' })"
        if (-not $original) {
            Add-Line '    not changed: its value could not be read'
            return
        }
        # Some answers are the whole command, others only the value.
        if (-not $original.StartsWith("$Header ")) { $original = "$Header $original" }
        $saved[$Header] = $original
    }
    Invoke-Command2 "$Header $Value"
}

function Restore-Settings {
    if ($saved.Count -eq 0 -and -not $script:runAgain) { return }
    Write-Host '... putting the settings back'
    Add-Line
    Add-Line '[settings put back]'
    foreach ($command in @($saved.Values)) {
        if ($command -like 'C1:TRLV *') { Set-SiglentLevel (($command -split ' ')[-1]) } else { Invoke-Command2 $command }
    }
    if ($script:runAgain) { Invoke-Command2 $script:runAgain }
    $saved.Clear()
    $script:runAgain = ''
}

# Every n-th sample, so that about 1400 cover the whole record.
function Get-Every([string]$Answer) {
    if (($Answer -split ' ')[-1] -notmatch '^([0-9.eE+-]+)\s*([kKM]?)') { return 1 }
    $count = [double]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture)
    if ($Matches[2] -ceq 'M') { $count *= 1000000 } elseif ($Matches[2]) { $count *= 1000 }
    return [int][Math]::Max(1, [Math]::Floor($count / 1400))
}

# The trigger level. Some firmware multiplies what it is sent by the probe factor, and
# answers with the product: then it is sent divided by it.
function Get-Value([string]$Question) {
    $answer = Get-Text $target $Question
    if (($answer -split ' ')[-1] -notmatch '^[0-9.+-]+([eE][+-]?[0-9]+)?') { return $null }
    return [double]::Parse($Matches[0], [Globalization.CultureInfo]::InvariantCulture)
}

function Set-SiglentLevel([string]$Level) {
    Set-Value 'C1:TRLV' $Level
    Add-Said 'C1:TRLV?'
    $culture = [Globalization.CultureInfo]::InvariantCulture
    $want = [double]::Parse($Level.TrimEnd('V'), $culture)
    $got = Get-Value 'C1:TRLV?'
    $factor = Get-Value 'C1:ATTN?'
    # Off by more than a tenth of a division: not what was sent.
    if ($null -ne $got -and $factor -gt 0 -and [Math]::Abs($got - $want) -gt 0.1 * (Get-Value 'C1:VDIV?')) {
        Invoke-Command2 "C1:TRLV $(($want / $factor).ToString('0.####E+0', $culture))V"
        Add-Said 'C1:TRLV?'
    }
}

# What the scope says it is doing. SAST? can stay unanswered once it has stopped.
function Add-SiglentState {
    $mode = Get-Text $target 'TRMD?'
    Add-Line "TRMD? -> $(if ($mode) { $mode } else { '(no answer)' })"
    Add-Said 'INR?'
    if ($mode -notlike '*STOP*') { Add-Said 'SAST?' }
}

function Add-SiglentStep([string]$Command, [int]$Seconds) {
    Invoke-Command2 $Command
    Add-SiglentState
    Start-Sleep -Seconds $Seconds
    Add-SiglentState
}

# How it arms, forces and stops: first with the level above the signal, then in it.
function Add-SiglentStates([bool]$New) {
    Add-Line
    Add-Line 'states: no trigger comes'
    Set-Value 'C1:OFST' '-1V'
    Set-Value 'TRDL' '0S'
    Set-Value 'C1:TRSL' 'POS'
    Set-SiglentLevel '4.8V'
    Add-SiglentStep 'STOP' 0
    Add-SiglentStep 'TRMD SINGLE' 1
    Add-SiglentStep 'FRTR' 1
    Add-SiglentStep 'STOP' 0
    Add-SiglentStep 'ARM' 1
    Add-SiglentStep 'FRTR' 1
    Add-SiglentStep 'ARM' 1
    Add-SiglentStep 'TRMD AUTO' 1
    Add-SiglentStep 'STOP' 0
    if ($New) {
        foreach ($command in ':TRIGger:MODE SINGle', ':TRIGger:MODE FTRIG', ':TRIGger:MODE AUTO', ':TRIGger:STOP') {
            Invoke-Command2 $command
            Add-Said ':TRIGger:STATus?'
            Start-Sleep -Seconds 1
            Add-Said ':TRIGger:STATus?'
        }
    }
    Add-Line
    Add-Line 'states: the signal triggers'
    Set-SiglentLevel '1.5V'
    Add-SiglentStep 'STOP' 0
    Add-SiglentStep 'TRMD SINGLE' 1
    Add-Line
    Add-Line 'channels: both off, then a setting of one that is off'
    Set-Value 'C2:TRA' 'OFF'
    Set-Value 'C1:TRA' 'OFF'
    Add-Said 'C1:TRA?'
    Add-Said 'C2:TRA?'
    Set-Value 'C1:TRA' 'ON'
    Set-Value 'C2:TRA' 'OFF'
    Add-Said 'C2:TRA?'
    Set-Value 'C2:CPL' 'D1M'
    Add-Said 'C2:TRA?'
}

function Add-SiglentCapture([bool]$New) {
    foreach ($q in 'SAST?', 'C1:ATTN?', 'C1:VDIV?', 'C1:OFST?', 'TDIV?', 'TRDL?', 'C1:TRLV?', 'C1:TRSL?', 'SARA?', 'SANU? C1') {
        Add-Said $q
    }
    $every = Get-Every (Get-Text $target 'SANU? C1')
    Add-Block $target 'C1:WF? DESC' 20 400
    Set-Value 'WFSU' "SP,$every,NP,1400,FP,0"
    Add-Said 'WFSU?'
    Add-Block $target 'C1:WF? DAT2' 90 12000
    if ($New) {
        foreach ($q in ':TIMebase:DELay?', ':TRIGger:EDGE:LEVel?', ':ACQuire:MDEPth?') { Add-Said $q }
        Set-Value ':WAVeform:SOURce' 'C1'
        Set-Value ':WAVeform:STARt' '0'
        Set-Value ':WAVeform:INTerval' "$every"
        Set-Value ':WAVeform:POINt' '1400'
        Add-Block $target ':WAVeform:PREamble?' 20 400
        Add-Block $target ':WAVeform:DATA?' 90 12000
    }
}

function Invoke-SiglentRound {
    $new = [bool](Get-Text $target ':ACQuire:SRATe?')
    Set-Value 'C1:TRA' 'ON'
    Set-Value 'C1:ATTN' '10'
    Set-Value 'C1:VDIV' '1.3V'
    Add-Said 'C1:VDIV?'
    Set-Value 'C1:VDIV' '1V'
    Set-Value 'C1:OFST' '-1V'
    Set-Value 'C1:CPL' 'D1M'
    Set-Value 'TDIV' '300US'
    Add-Said 'TDIV?'
    Set-Value 'TDIV' '500US'
    Set-Value 'TRDL' '0S'
    Set-Value 'TRSE' 'EDGE,SR,C1,HT,OFF'
    Set-SiglentLevel '1.5V'
    Set-Value 'C1:TRSL' 'POS'
    Set-Value 'TRMD' 'AUTO'
    Start-Sleep -Seconds 2
    Add-Line
    Add-Line 'capture A: running, offset -1 V, delay 0'
    Add-SiglentCapture $new
    Add-Line
    Add-Line 'capture B: single, offset 0 V, delay 1 ms, falling edge'
    Set-Value 'C1:OFST' '0V'
    Set-Value 'TRDL' '1MS'
    Set-Value 'C1:TRSL' 'NEG'
    # A second command to arm would stop it.
    Invoke-Command2 'STOP'
    Set-Value 'TRMD' 'SINGLE'
    Start-Sleep -Seconds 2
    Add-SiglentCapture $new
    Add-SiglentStates $new
    $script:runAgain = 'TRMD AUTO'
}

function Add-RigolCapture {
    foreach ($q in ':TRIGger:STATus?', ':CHANnel1:SCALe?', ':CHANnel1:OFFSet?', ':TIMebase:MAIN:SCALe?',
        ':TIMebase:MAIN:OFFSet?', ':TRIGger:EDGe:LEVel?', ':ACQuire:SRATe?', ':ACQuire:MDEPth?') {
        Add-Said $q
    }
    Add-Block $target ':WAVeform:PREamble?' 20 400
    Add-Block $target ':WAVeform:DATA?' 90 12000
}

function Invoke-RigolRound {
    $status = Get-Text $target ':TRIGger:STATus?'
    if ($status) { $script:runAgain = $(if ($status -eq 'STOP') { ':STOP' } else { ':RUN' }) }
    Set-Value ':CHANnel1:DISPlay' '1'
    Set-Value ':CHANnel1:PROBe' '10'
    Set-Value ':CHANnel1:SCALe' '1.3'
    Add-Said ':CHANnel1:SCALe?'
    Set-Value ':CHANnel1:SCALe' '1'
    Set-Value ':CHANnel1:OFFSet' '-1'
    Set-Value ':CHANnel1:COUPling' 'DC'
    Set-Value ':TIMebase:MAIN:SCALe' '0.0003'
    Add-Said ':TIMebase:MAIN:SCALe?'
    Set-Value ':TIMebase:MAIN:SCALe' '0.0005'
    Set-Value ':TIMebase:MAIN:OFFSet' '0'
    Set-Value ':TRIGger:MODE' 'EDGE'
    Set-Value ':TRIGger:EDGe:SOURce' 'CHANnel1'
    Set-Value ':TRIGger:EDGe:LEVel' '1.5'
    Set-Value ':TRIGger:EDGe:SLOPe' 'POSitive'
    Set-Value ':TRIGger:SWEep' 'AUTO'
    Set-Value ':WAVeform:SOURce' 'CHANnel1'
    Set-Value ':WAVeform:MODE' 'NORMal'
    Set-Value ':WAVeform:FORMat' 'BYTE'
    Invoke-Command2 ':RUN'
    Start-Sleep -Seconds 2
    Add-Line
    Add-Line 'capture A: running, offset -1 V, delay 0'
    Add-RigolCapture
    Add-Line
    Add-Line 'capture B: single, offset 0 V, delay 1 ms, falling edge'
    Set-Value ':CHANnel1:OFFSet' '0'
    Set-Value ':TIMebase:MAIN:OFFSet' '0.001'
    Set-Value ':TRIGger:EDGe:SLOPe' 'NEGative'
    Invoke-Command2 ':SINGle'
    Start-Sleep -Seconds 2
    Add-RigolCapture
    Add-RigolStates
}

# The state at once, and a few times as it goes on.
function Add-States([string]$Question, [string]$Command) {
    Invoke-Command2 $Command
    foreach ($n in 1..4) {
        Add-Said $Question
        Start-Sleep -Milliseconds 300
    }
}

# How it arms and forces: first with the level above the signal, then in it.
function Add-RigolStates {
    $state = ':TRIGger:STATus?'
    Add-Line
    Add-Line 'states: no trigger comes (offset 0 V, level 4.5 V, the signal 0 to 3 V)'
    Set-Value ':CHANnel1:OFFSet' '0'
    Set-Value ':TIMebase:MAIN:OFFSet' '0'
    Set-Value ':TRIGger:EDGe:SLOPe' 'POSitive'
    Set-Value ':TRIGger:EDGe:LEVel' '4.5'
    Add-Said ':TRIGger:EDGe:LEVel?'
    foreach ($command in ':SINGle', ':TFORce', ':SINGle', ':STOP') { Add-States $state $command }
    Add-Line
    Add-Line 'states: the signal triggers'
    Set-Value ':TRIGger:EDGe:LEVel' '1.5'
    Add-States $state ':SINGle'
    Add-Line
    Add-Line 'a trigger on a hidden channel, and one hidden afterwards'
    Set-Value ':CHANnel2:DISPlay' '0'
    Set-Value ':TRIGger:EDGe:SOURce' 'CHANnel2'
    Add-Said ':TRIGger:EDGe:SOURce?'
    Set-Value ':CHANnel2:DISPlay' '1'
    Set-Value ':TRIGger:EDGe:SOURce' 'CHANnel2'
    Set-Value ':CHANnel2:DISPlay' '0'
    Add-Said ':TRIGger:EDGe:SOURce?'
    Set-Value ':TRIGger:EDGe:SOURce' 'CHANnel1'
    # Shown, so that a trigger that was on it can be put back.
    Set-Value ':CHANnel2:DISPlay' '1'
    Add-Line
    Add-Line 'capture C: 200 ms/div, forced before the screen was filled'
    Set-Value ':TIMebase:MAIN:SCALe' '0.2'
    Set-Value ':TRIGger:EDGe:LEVel' '4.5'
    foreach ($command in ':SINGle', ':TFORce', ':STOP') { Add-States $state $command }
    Add-Said ':WAVeform:STARt?'
    Add-Said ':WAVeform:POINts?'
    Add-RigolCapture
    Set-Value ':TIMebase:MAIN:SCALe' '0.0005'
    Set-Value ':TRIGger:EDGe:LEVel' '1.5'
}

function Add-RohdeCapture {
    foreach ($q in 'ACQuire:STATe?', 'CHANnel1:SCALe?', 'CHANnel1:OFFSet?', 'CHANnel1:POSition?', 'TIMebase:SCALe?',
        'TIMebase:POSition?', 'TRIGger:A:LEVel1?', 'ACQuire:SRATe?', 'CHANnel1:DATA:HEADer?',
        'CHANnel1:DATA:XORigin?', 'CHANnel1:DATA:XINCrement?', 'CHANnel1:DATA:YORigin?',
        'CHANnel1:DATA:YINCrement?', 'CHANnel1:DATA:YRESolution?') {
        Add-Said $q
    }
    Add-Block $target 'CHANnel1:DATA?' 90 12000
}

# What STOP, COMPlete and BREak stand for, and which way the offset counts.
function Add-RohdeStates {
    $state = 'ACQuire:STATe?'
    Add-Line
    Add-Line 'states: no trigger comes (level 4.5 V, the signal 0 to 3 V)'
    Set-Value 'TRIGger:A:EDGE:SLOPe' 'POSitive'
    Set-Value 'TRIGger:A:MODE' 'NORMal'
    Set-Value 'TRIGger:A:LEVel1' '4.5'
    Add-Said 'TRIGger:A:LEVel1?'
    foreach ($command in 'SINGle', '*TRG', 'SINGle', 'ACQuire:STATe BREak', 'SINGle', 'ACQuire:STATe STOP', 'STOP') {
        Add-States $state $command
    }
    Add-Line
    Add-Line 'states: the signal triggers'
    Set-Value 'TRIGger:A:LEVel1' '1.5'
    Add-States $state 'SINGle'
    Add-Line
    Add-Line 'capture C: position 0, offset 1 V, delay 0, rising edge'
    Set-Value 'CHANnel1:OFFSet' '1'
    Set-Value 'TIMebase:POSition' '0'
    Invoke-Command2 'SINGle'
    Start-Sleep -Seconds 2
    Add-RohdeCapture
    Add-Line
    Add-Line 'a trigger on a channel that is off'
    Set-Value 'CHANnel2:STATe' '0'
    Set-Value 'TRIGger:A:SOURce' 'CH2'
    Add-Said 'TRIGger:A:SOURce?'
    Add-Said 'CHANnel2:STATe?'
    Set-Value 'TRIGger:A:SOURce' 'CH1'
}

function Invoke-RohdeRound {
    $state = Get-Text $target 'ACQuire:STATe?'
    if ($state) { $script:runAgain = $(if ($state -match '^(STOP|COMP|BRE)') { 'STOP' } else { 'RUN' }) }
    Set-Value 'CHANnel1:STATe' '1'
    Set-Value 'CHANnel1:SCALe' '1.3'
    Add-Said 'CHANnel1:SCALe?'
    Set-Value 'CHANnel1:SCALe' '1'
    Set-Value 'CHANnel1:OFFSet' '0'
    Set-Value 'CHANnel1:POSition' '-1'
    Set-Value 'CHANnel1:COUPling' 'DCLimit'
    Set-Value 'TIMebase:SCALe' '3E-4'
    Add-Said 'TIMebase:SCALe?'
    Set-Value 'TIMebase:SCALe' '5E-4'
    Set-Value 'TIMebase:POSition' '0'
    Set-Value 'TRIGger:A:SOURce' 'CH1'
    Set-Value 'TRIGger:A:LEVel1' '1.5'
    Set-Value 'TRIGger:A:EDGE:SLOPe' 'POSitive'
    Set-Value 'TRIGger:A:MODE' 'AUTO'
    Set-Value 'FORMat:DATA' 'UINT,8'
    Invoke-Command2 'RUN'
    Start-Sleep -Seconds 2
    Add-Line
    Add-Line 'capture A: running, position -1 div, delay 0'
    Add-RohdeCapture
    Add-Line
    Add-Line 'capture B: single, position 0, delay 1 ms, falling edge'
    Set-Value 'CHANnel1:POSition' '0'
    Set-Value 'TIMebase:POSition' '1E-3'
    Set-Value 'TRIGger:A:EDGE:SLOPe' 'NEGative'
    Invoke-Command2 'SINGle'
    Start-Sleep -Seconds 2
    Add-RohdeCapture
    Add-RohdeStates
}

function Invoke-SecondRound([string]$HostName, [string]$Family) {
    $script:target = $HostName
    $script:round = $Family
    Add-Sub 'second round'
    if ('siglent', 'rigol', 'rohde' -notcontains $Family) { Add-Line 'not written for this make yet'; return }
    Write-Host ''
    Write-Host "Second round on ${HostName}: it changes settings and puts them back at the end."
    Write-Host "Connect CH1's probe, switched to 10X, to the probe compensation output."
    if ($Family -eq 'rohde') { Write-Host "Set CH1's probe factor on the scope to 10X too (this script cannot)." }
    $null = Read-Host 'Press Enter when ready, or Ctrl-C to stop'
    try {
        if ($Family -eq 'siglent') { Invoke-SiglentRound }
        elseif ($Family -eq 'rigol') { Invoke-RigolRound }
        else { Invoke-RohdeRound }
    } finally {
        Restore-Settings
        $script:round = ''
        Save-Report
    }
}

Add-Line 'OWNO Scope: instruments on the LAN, report format 1'
Add-Line "script: scope-info.ps1 $ScriptVersion"
Add-Line ('date: {0:yyyy-MM-dd HH:mm:ss} UTC' -f [DateTime]::UtcNow)
Add-Line "system: $([Environment]::OSVersion.VersionString), PowerShell $($PSVersionTable.PSVersion)"
if ($Ownoscope) {
    Add-Line "ownoscope: $((Invoke-Ownoscope @('--version')).Text.Trim()) ($Ownoscope)"
} else {
    Add-Line 'ownoscope: not found (only the standard tools were used)'
    Write-Warning 'ownoscope.exe was not found: give it with -Ownoscope PATH'
}

# This computer's IPv4 addresses.
$own = @()
Add-Section 'network of this computer'
foreach ($nic in [Net.NetworkInformation.NetworkInterface]::GetAllNetworkInterfaces()) {
    if ($nic.OperationalStatus -ne 'Up' -or $nic.NetworkInterfaceType -eq 'Loopback') { continue }
    foreach ($entry in $nic.GetIPProperties().UnicastAddresses) {
        if ($entry.Address.AddressFamily -ne 'InterNetwork') { continue }
        $own += $entry.Address.ToString()
        Add-Line "    $($nic.Name): $($entry.Address) mask $($entry.IPv4Mask)"
    }
}

$hosts = @($Address | Where-Object { $_ })
$search = ''
if ($Ownoscope) {
    Add-Section 'search: ownoscope'
    $search = Add-Ownoscope @('--list-devices', '--network')
    foreach ($line in ($search -split "\r?\n")) {
        if ($line -match '^scpi:(tcp|vxi11|hislip):(\[[^\]]+\]|[^: ]+)') {
            $hosts += $Matches[2].Trim('[', ']')
        }
    }
}

if ($Sweep) {
    Add-Section 'search: sweep of the /24 networks (ports 111, $rawPorts)'
    foreach ($address4 in $own) {
        if ($address4 -like '169.254.*') { continue }
        $base = $address4.Substring(0, $address4.LastIndexOf('.'))
        Add-Line "$base.1 to $base.254"
        $tries = foreach ($n in 1..254) {
            foreach ($port in @(111) + $rawPorts) {
                $client = New-Object System.Net.Sockets.TcpClient
                @{ Host = "$base.$n"; Client = $client; Task = $client.ConnectAsync("$base.$n", $port) }
            }
        }
        Start-Sleep -Seconds 3
        foreach ($try in $tries) {
            if ($try.Task.IsCompleted -and $try.Client.Connected -and
                $own -notcontains $try.Host -and $hosts -notcontains $try.Host) {
                $hosts += $try.Host
                Add-Line "    answers: $($try.Host)"
            }
            $try.Client.Close()
        }
    }
}

$hosts = @($hosts | Select-Object -Unique)
Add-Line
Add-Line "instruments: $($hosts.Count)"

foreach ($instrument in $hosts) {
    Add-Section "instrument $instrument"
    if (Get-Command Get-NetNeighbor -ErrorAction SilentlyContinue) {
        $neighbour = Get-NetNeighbor -IPAddress $instrument -ErrorAction SilentlyContinue | Select-Object -First 1
        Add-Line "mac address: $(if ($neighbour) { $neighbour.LinkLayerAddress } else { 'unknown' })"
    }

    Add-Sub 'ports'
    $openRaw = @()
    foreach ($port in @(80, 111, 4880, 5024) + $rawPorts) {
        if (Test-Port $instrument $port) {
            Add-Line "${port}: open"
            if ($rawPorts -contains $port) { $openRaw += $port }
        } else {
            Add-Line "${port}: closed or filtered"
        }
    }

    Add-Sub 'identification'
    $idn = ''
    $rawport = 0
    foreach ($port in $openRaw) {
        $rawport = $port
        $answer = Get-Text $instrument '*IDN?'
        Add-Line "raw socket, port ${port}: *IDN? -> $(if ($answer) { $answer } else { '(no answer)' })"
        if ($answer -match ',') { $idn = $answer; break }
        $rawport = 0
    }
    if ($Ownoscope) {
        # Every way the search found, and the usual ones.
        $connections = @()
        foreach ($line in ($search -split "\r?\n")) {
            $first = ($line -split '\s+')[0]
            if ($first -match '^scpi:(tcp|vxi11|hislip):' -and ($first -split ':')[2] -eq $instrument) {
                $connections += $first
            }
        }
        $tcpPort = $(if ($rawport) { $rawport } else { 5025 })
        $connections += "scpi:tcp:${instrument}:$tcpPort", "scpi:vxi11:${instrument}:inst0",
            "scpi:hislip:${instrument}:4880:hislip0"
        foreach ($connection in ($connections | Select-Object -Unique)) {
            $said = Add-Ownoscope @('--scpi-query', $connection, '*IDN?')
            if (-not $idn -and $said -match '(?m)^\*IDN\? -> ([^\r\n]+)') { $idn = $Matches[1] }
        }
    }

    Add-Sub 'LXI identification page'
    try {
        $page = (Invoke-WebRequest -Uri "http://$instrument/lxi/identification" -UseBasicParsing -TimeoutSec 5).Content
        if ($page -is [byte[]]) { $page = [Text.Encoding]::UTF8.GetString($page) }
        Add-Indented $page.Substring(0, [Math]::Min(20000, $page.Length))
    } catch {
        Add-Line '(none)'
    }

    $family = Get-Family $idn
    if ($All) {
        $asked = $questionsFor.Values | ForEach-Object { $_ } | Select-Object -Unique
    } else {
        $asked = $questionsFor[$family]
    }
    $questions = @('*IDN?', '*OPT?') + $asked + @('SYSTem:ERRor?')
    $blocks = @($blocksFor[$family].Always)
    if ($Waveform) { $blocks += $blocksFor[$family].Samples }

    Add-Sub 'questions'
    Add-Line "command set: $family"
    if ($rawport) {
        Add-Line "over the raw socket, port $rawport"
        foreach ($question in $questions) {
            $answer = Get-Text $instrument $question
            Add-Line "$question -> $(if ($answer) { $answer } else { '(no answer)' })"
        }
        Add-Sub 'blocks'
        foreach ($question in $blocks) {
            if ($question -match 'DESC$|PREamble\?$') { Add-Block $instrument $question 20 400 }
            else { Add-Block $instrument $question 90 4096 }
        }
        if ($Signal -and $idn) { Invoke-SecondRound $instrument $family }
    } elseif ($Ownoscope -and $idn) {
        Add-Line 'no raw socket answered: over VXI-11 with ownoscope'
        foreach ($question in $questions) {
            $null = Add-Ownoscope @('--scpi-query', "scpi:vxi11:${instrument}:inst0", $question)
        }
    } else {
        Add-Line 'nothing answered *IDN?: nothing more asked'
    }
}

Add-Line
Add-Line '== end =='
Save-Report
Write-Host ''
Write-Host "Report written to $Out ($($hosts.Count) instrument(s))."
if ($hosts.Count -eq 0) {
    Write-Host "Nothing found. Run it again with the scope's IP address: .\scope-info.ps1 192.168.1.50"
}
