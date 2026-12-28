# Run with pwsh -NoProfile -File tests/migration.ps1 after building the release executable.
param([switch]$SyntheticVoice)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient
$repo = Split-Path -Parent $PSScriptRoot
$fixture = Join-Path $repo ("target\migration-" + [guid]::NewGuid())
$local = Join-Path $fixture "AppData\Local"
$clock = [Diagnostics.Stopwatch]::StartNew()
$trace = [Collections.Generic.List[string]]::new()

function Wait-FixtureState([string]$stage, [scriptblock]$ready) {
    $deadline = $clock.ElapsedMilliseconds + 12000
    do {
        if ($app.HasExited) { throw "V2OSC exited during $stage" }
        if (& $ready) { return }
        Start-Sleep -Milliseconds 50
    } while ($clock.ElapsedMilliseconds -lt $deadline)
    throw "Timed out waiting for $stage"
}

function Get-FixtureElements {
    $root.FindAll([System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.Condition]::TrueCondition)
}

function Invoke-FixtureButton([string]$name) {
    $buttons = @(Get-FixtureElements | Where-Object {
        $_.Current.Name -ceq $name -and $_.Current.ControlType.Id -eq [System.Windows.Automation.ControlType]::Button.Id
    })
    if ($buttons.Count -ne 1) { throw "Expected one $name button, found $($buttons.Count)" }
    $trace.Add("$($clock.ElapsedMilliseconds)ms invoke $name")
    $buttons[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

function Wait-FixtureReadings([string]$hat, [string]$top) {
    # The editor exposes raw values, unlike the Now wearing buttons. A complete
    # render proves the listener processed both updates before we proceed.
    Wait-FixtureState "Cap=$hat and Top=$top" {
        $names = (Get-FixtureElements | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join "|"
        $names.Contains("Cap|BOOL|$hat|") -and $names.Contains("Top|BOOL|$top|")
    }
}

function Send-FixturePacket([string]$text) {
    $bytes = [Text.Encoding]::ASCII.GetBytes($text)
    [void]$inject.Send($bytes, $bytes.Length, "127.0.0.1", $port + 1)
}

function Assert-FixturePacket([string]$stage, [string]$expected) {
    $source = [Net.IPEndPoint]::new([Net.IPAddress]::Loopback, 0)
    try { $bytes = $sink.Receive([ref]$source) }
    catch { throw "$stage expected $expected. $($_.Exception.Message)" }
    $actual = [Text.Encoding]::ASCII.GetString($bytes).Replace("`0"," ").Trim()
    $trace.Add("$($clock.ElapsedMilliseconds)ms $stage from $source $actual")
    if ($actual -cne $expected) { throw "$stage expected '$expected', got '$actual'" }
}

function Assert-FixtureQuiet([string]$stage) {
    if ($sink.Available) { Assert-FixturePacket $stage "<no packet>" }
}

$osc="$fixture\AppData\LocalLow\VRChat\VRChat\OSC\user\Avatars"
$old="$local\V2OSC"
New-Item -ItemType Directory -Path $osc,"$old\avatars" -Force | Out-Null
'{"wake":"robot","skip_welcome":true,"theme":"forest","listening":true,"whisper":true,"fix_files":true}'|Set-Content "$old\settings.json"
'{"controls":[{"name":"Cap","param":"Toggle/Hat","auto":false}]}' | Set-Content "$old\avatars\avtr_abc.json"
'{"id":"avtr_abc","name":"Demo","parameters":[{"name":"Toggle/Hat","input":{"address":"/avatar/parameters/Hat","type":"Bool"}},{"name":"Toggle/Top","input":{"address":"/avatar/parameters/Top","type":"Bool"}}]}'|Set-Content "$osc\avtr_abc.json"

# Bind the sink exclusively and check ownership of the listener before injecting.
$sink = $null
$inject = [Net.Sockets.UdpClient]::new()
$app = $null
$passed = $false
try {
    # Windows often assigns consecutive ephemeral ports to concurrent binds.
    # Each test uses an even/odd pair below that range so two runs cannot
    # consume one another's listener port. Probe both before starting the app.
    for ($attempt = 0; $attempt -lt 32; $attempt++) {
        $port = 2 * (Get-Random -Minimum 10000 -Maximum 20000)
        $sink = [Net.Sockets.UdpClient]::new()
        $probe = [Net.Sockets.UdpClient]::new()
        try {
            $sink.ExclusiveAddressUse = $true
            $probe.ExclusiveAddressUse = $true
            $sink.Client.Bind([Net.IPEndPoint]::new([Net.IPAddress]::Loopback, $port))
            $probe.Client.Bind([Net.IPEndPoint]::new([Net.IPAddress]::Loopback, $port + 1))
            break
        } catch [Net.Sockets.SocketException] {
            $sink.Dispose()
            $sink = $null
        } finally {
            $probe.Dispose()
        }
    }
    if (!$sink) { throw "No free OSC port pair" }
    $trace.Add("OSC sink $port, listener $($port+1)")
    $sink.Client.ReceiveTimeout = 4000
    $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $repo "target\release\v2osc.exe"))
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.WindowStyle = [Diagnostics.ProcessWindowStyle]::Hidden
    $start.Environment["USERPROFILE"] = $fixture
    $start.Environment["LOCALAPPDATA"] = $local
    $start.Environment["APPDATA"] = Join-Path $fixture "AppData\Roaming"
    $start.Environment["WEBVIEW2_USER_DATA_FOLDER"] = Join-Path $fixture "webview"
    $start.Environment["V2OSC_OSC_PORT"] = "$port"
    # Only one V2OSC may run. A name of its own lets this one run beside yours.
    $start.Environment["V2OSC_TEST_INSTANCE"] = Split-Path -Leaf $fixture
    if ($SyntheticVoice) {
        $sink.Client.ReceiveTimeout = 18000
        $wav = Join-Path $fixture "command.wav"
        $previousWav = $env:V2OSC_TEST_WAV
        $env:V2OSC_TEST_WAV = $wav
        try {
            powershell.exe -NoProfile -OutputFormat Text -Command {
                $ErrorActionPreference = "Stop"
                Add-Type -AssemblyName System.Speech
                $voice = New-Object System.Speech.Synthesis.SpeechSynthesizer
                $voice.SetOutputToWaveFile($env:V2OSC_TEST_WAV)
                $voice.SpeakSsml('<speak version="1.0" xmlns="http://www.w3.org/2001/10/synthesis" xml:lang="en-US"><break time="1s"/>robot cap on<break time="4s"/></speak>')
                $voice.Dispose()
            }
            if ($LASTEXITCODE -ne 0) { throw "Speech synthesis failed" }
        } finally { $env:V2OSC_TEST_WAV = $previousWav }
        foreach ($key in @($start.Environment.Keys)) {
            if ($key -match '^V2OSC_(STT|TTS)_') { [void]$start.Environment.Remove($key) }
        }
        $start.Environment["V2OSC_TEST_WAV_MIC"] = $wav
    }
    $app = [Diagnostics.Process]::Start($start)
    $profilePath = Join-Path $local "V2OSC-Rust\profile.json"
    Wait-FixtureState "profile and window" {
        $app.Refresh()
        $app.MainWindowHandle -ne 0 -and (Test-Path -LiteralPath $profilePath)
    }
    $settings = (Get-Content -LiteralPath $profilePath -Raw | ConvertFrom-Json).settings
    if ($settings.wake -ne 'robot' -or $settings.fix_files -or $settings.skip_welcome -or $settings.retryRemote -or !$settings.whisper) { throw "Import failure" }
    if (!(Get-NetUDPEndpoint -LocalPort ($port+1) -OwningProcess $app.Id -ErrorAction SilentlyContinue)) {
        throw "V2OSC does not own the fixture listener on port $($port+1)"
    }
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    # The Python app's "Don't show this again" doesn't cover the questions of this edition.
    Wait-FixtureState "the welcome dialog" {
        @(Get-FixtureElements | ForEach-Object { $_.Current.Name }) -ccontains "Continue"
    }
    Invoke-FixtureButton "Continue"
    Wait-FixtureState "the closed welcome dialog" {
        @(Get-FixtureElements | ForEach-Object { $_.Current.Name }) -cnotcontains "Continue"
    }
    Send-FixturePacket "/avatar/change`0`0,s`0`0avtr_abc`0`0`0`0"
    Send-FixturePacket "/avatar/parameters/Hat`0`0,F`0`0"
    Send-FixturePacket "/avatar/parameters/Top`0`0,T`0`0"
    Wait-FixtureState "imported control and paused microphone" {
        $names = Get-FixtureElements | ForEach-Object { $_.Current.Name }
        $names -contains "Cap" -and $names -contains "Paused"
    }
    Invoke-FixtureButton "Edit toggles"
    Wait-FixtureReadings Off On
    Assert-FixtureQuiet "Before Send"
    if ($SyntheticVoice) {
        Invoke-FixtureButton "Resume"
        # Another voice program on this PC keeps V2OSC paused. The WAV can't reach that program.
        Wait-FixtureState "listening" {
            $names = @(Get-FixtureElements | ForEach-Object { $_.Current.Name })
            if ($names -contains "Listen anyway") { Invoke-FixtureButton "Listen anyway" }
            [bool]($names -like "Listening for*")
        }
    }
    else {
        $inputBox = Get-FixtureElements | Where-Object { $_.Current.Name -eq "Command" } | Select-Object -First 1
        $inputBox.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue("Robot, cap on")
        Invoke-FixtureButton "Send"
    }
    Assert-FixturePacket "Send" "/avatar/parameters/Hat  ,T"

    # Inject the reaction immediately, inside the 500 ms capture window.
    Send-FixturePacket "/avatar/parameters/Top`0`0,F`0`0"
    Wait-FixtureReadings On Off
    Assert-FixtureQuiet "Before Undo"
    Invoke-FixtureButton "Undo"
    Assert-FixturePacket "Undo direct" "/avatar/parameters/Hat  ,F"
    Assert-FixturePacket "Undo indirect" "/avatar/parameters/Top  ,T"
    Wait-FixtureReadings Off On
    Assert-FixtureQuiet "After Undo"
    $passed = $true
    Write-Output "Import and undo smoke test passed"
} catch {
    Write-Warning ("Fixture $fixture" + [Environment]::NewLine + ($trace -join [Environment]::NewLine))
    throw
} finally {
    $inject.Dispose()
    if ($sink) { $sink.Dispose() }
    if ($app) {
        if (!$app.HasExited) { $app.Kill(); $app.WaitForExit() }
        $app.Dispose()
    }
    if ($passed) {
        $resolved = (Resolve-Path -LiteralPath $fixture).Path
        if ((Split-Path -Parent $resolved) -eq (Join-Path $repo "target") -and
            (Split-Path -Leaf $resolved) -match '^migration-[a-f0-9-]{36}$') {
            Remove-Item -LiteralPath $resolved -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}
