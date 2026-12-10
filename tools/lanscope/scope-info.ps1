# Gathers information on oscilloscopes (and other SCPI instruments) on the LAN into one
# text file, for writing a driver. It only asks questions: no setting is changed.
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
    [switch]$All
)

$ScriptVersion = 1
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
        ':WAVeform:FORMat?', ':WAVeform:POINts?', ':WAVeform:PREamble?' )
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
        'CHANnel1:DATA:HEADer?' )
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
