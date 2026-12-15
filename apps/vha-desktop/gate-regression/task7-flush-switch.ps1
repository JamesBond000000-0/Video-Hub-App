# Task 7 fix round 1: flush-before-switch GUI verification.
# Flow per trial (3 trials):
#   launch (fresh portable settings) -> open hub copy A ->
#   break A's save (hub file replaced by a directory) -> Play:
#   increment save fails, dirty=true ("visible but unsaved") ->
#   header open-hub to hub copy B -> flush of A fails -> exactly one
#   error dialog ("The current hub could not be saved. The other hub
#   was not opened."), switch refused, still on hub A, process alive ->
#   fix A's writability -> retry open B -> flush persists A's increment
#   (timesPlayed>=1 on disk) and B opens -> clean X exits.
# Hub copies: fresh per trial under %TEMP%\opencode\task7-flush-trials,
# inputDirs rewritten to a nonexistent folder (Play launch then fails
# harmlessly; aniota is never referenced). The pristine spike hub is
# only read as the copy source. Outcome classes: PASS / APP_FAIL /
# AUTO_FAIL (automation could not drive the UI; recorded separately).
param([int]$Trials = 3)
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPlay     = JP @(0x518D,0x751F)
$NeedleRender = 'rendering 0..1 of 1'
$NeedleUnsaved = 'visible but unsaved'
$NeedleFlushDialog = 'The current hub could not be saved. The other hub was not opened.'
$NeedleFlushStatus = 'hub open aborted: previous hub could not be saved'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$SpikeHub = Join-Path $env:TEMP 'opencode\dioxus-spike-hub\gerrardon.vha2'
$TrialBase = Join-Path $env:TEMP 'opencode\task7-flush-trials'
$ShotDir  = Join-Path $env:TEMP 'opencode\task7-flush-shots'
$LogDir   = Join-Path $env:TEMP 'opencode\task7-flush-logs'
$OutDir   = Join-Path $PSScriptRoot 'task7-out'
$ResultsJsonl = Join-Path $OutDir 'task7-flush-switch-results.jsonl'
$WindowTitle = 'Video Hub App 3'
$NonexistentInput = Join-Path $env:TEMP 'opencode\task7-nonexistent-input'

New-Item -ItemType Directory -Force -Path $ShotDir, $LogDir, $OutDir, $TrialBase | Out-Null
if (Test-Path $NonexistentInput) { Remove-Item $NonexistentInput -Recurse -Force }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECTF1 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32F1 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECTF1 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@

function Save-FullScreenshot([string]$path) {
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $vs.Width, $vs.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($vs.X, $vs.Y, 0, 0, $bmp.Size)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

function Get-Buttons($root) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
    return $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
}

function Invoke-ButtonByName($root, [string]$name) {
    foreach ($b in (Get-Buttons $root)) {
        if ($b.Current.Name -eq $name -or $b.Current.Name.Contains($name)) {
            $inv = $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
            $inv.Invoke()
            return $true
        }
    }
    return $false
}

function Test-TextPresent($root, [string]$needle) {
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) {
        try {
            $n = $el.Current.Name
            if ($n -and $n.Contains($needle)) { return $n }
        } catch {}
    }
    return $null
}

function Wait-Text($root, [string]$needle, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { $t = Test-TextPresent $root $needle; if ($t) { return $t } } catch {}
        Start-Sleep -Milliseconds 400
    }
    return $null
}

function Mouse-Move([int]$x, [int]$y) {
    [void][Win32F1]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}

function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32F1]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32F1]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}

function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECTF1
    [void][Win32F1]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

function Wait-Exited($proc, [int]$seconds) {
    for ($i = 0; $i -lt ($seconds * 4); $i++) {
        $proc.Refresh()
        if ($proc.HasExited) { return $true }
        Start-Sleep -Milliseconds 250
    }
    $proc.Refresh()
    return $proc.HasExited
}

function Get-DialogWindows([int]$pid_) {
    $out = @()
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $children = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $children) {
        try {
            if ($el.Current.ProcessId -eq $pid_ -and $el.Current.ClassName -eq '#32770') { $out += $el }
        } catch {}
    }
    return $out
}

function Find-TileRect($root) {
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) {
        try {
            $ct = $el.Current.ControlType.ProgrammaticName
            if ($ct -match 'Image') {
                $r = $el.Current.BoundingRectangle
                if ($r.Width -gt 100 -and $r.Height -gt 60) { return $r }
            }
        } catch {}
    }
    return $null
}

function Open-HubViaDialog($root, $proc, [IntPtr]$hwnd, [string]$hubPath) {
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub button not invoked" }
    Start-Sleep -Milliseconds 1800
    $dlgs = @(Get-DialogWindows $proc.Id)
    if ($dlgs.Count -lt 1) { throw "native file dialog did not appear" }
    try { [void][Win32F1]::SetForegroundWindow([IntPtr]$dlgs[0].Current.NativeWindowHandle) } catch {}
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait($hubPath)
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 600
    [void][Win32F1]::SetForegroundWindow($hwnd)
}

function Dismiss-ErrorDialog($root) {
    Start-Sleep -Milliseconds 600
    try { return Invoke-ButtonByName $root (JP @(0x9589,0x3058,0x308B)) } catch { return $false }
}

function Read-TimesPlayed([string]$hubFile) {
    try {
        $j = Get-Content $hubFile -Raw | ConvertFrom-Json
        return [int]$j.images[0].timesPlayed
    } catch { return -1 }
}

function New-TrialHub([string]$dest, [string]$hubName) {
    $hubJson = Get-Content $SpikeHub -Raw | ConvertFrom-Json
    $hubJson.hubName = $hubName
    $hubJson.inputDirs.'0'.path = $NonexistentInput
    $hubJson.inputDirs.'0'.watch = $false
    $hubJson.images[0].timesPlayed = 0
    $hubText = $hubJson | ConvertTo-Json -Depth 100
    [System.IO.File]::WriteAllText($dest, $hubText, (New-Object System.Text.UTF8Encoding($false)))
    return (Get-FileHash $dest -Algorithm SHA256).Hash
}

$origSha = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
Write-Output "origSpikeSha=$origSha exe=$Exe trials=$Trials"
if ($origSha -ne '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B') {
    Write-Output "WARNING: spike hub SHA differs from known value before trials"
}

$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
$counts = @{ PASS = 0; APP_FAIL = 0; AUTO_FAIL = 0 }

for ($trial = 1; $trial -le $Trials; $trial++) {
    $tag = "flush-{0:D2}" -f $trial
    $trialRoot = Join-Path $TrialBase $tag
    $portable = Join-Path $trialRoot 'portable'
    $hubAFile = Join-Path $trialRoot 'hubA\gerrardon.vha2'
    $hubBFile = Join-Path $trialRoot 'hubB\other.vha2'
    $stashA = Join-Path $trialRoot 'hubA\gerrardon.stash.vha2'
    $appOut = Join-Path $LogDir "app-$tag.out.log"
    $appErr = Join-Path $LogDir "app-$tag.err.log"
    $note = @()
    $outcome = 'AUTO_FAIL'
    $appFail = $false
    $proc = $null
    $hwnd = [IntPtr]::Zero
    $dirtyConfirmed = $null; $flushDialog = $null; $flushStatus = $null
    $refusedOk = $null; $hubATimesPlayed = $null; $exitedAfterClose = $null
    try {
        if (Test-Path $trialRoot) { Remove-Item $trialRoot -Recurse -Force }
        New-Item -ItemType Directory -Force -Path $portable, (Split-Path $hubAFile), (Split-Path $hubBFile) | Out-Null
        $shaA = New-TrialHub $hubAFile 'hub-a'
        $shaB = New-TrialHub $hubBFile 'hub-b'
        $note += "hubASha=$shaA hubBSha=$shaB"

        $env:PORTABLE_EXECUTABLE_DIR = $portable
        $proc = Start-Process -FilePath $Exe -PassThru -RedirectStandardOutput $appOut -RedirectStandardError $appErr
        for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
            Start-Sleep -Milliseconds 250
            $proc.Refresh()
            if ($proc.HasExited) { throw "app exited during launch, code=$($proc.ExitCode)" }
            if ($proc.MainWindowTitle -eq $WindowTitle) { $hwnd = $proc.MainWindowHandle }
        }
        if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
        $note += "hwnd=$hwnd pid=$($proc.Id)"

        [void][Win32F1]::SetForegroundWindow($hwnd)
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
        $ready = $false
        for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
            Start-Sleep -Milliseconds 500
            try {
                $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
                $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
                $ready = ($names -contains $BtnHome) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings)
            } catch {}
        }
        if (-not $ready) { throw "header buttons not ready" }
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-01-start.png") } catch {}

        # Open hub A.
        Open-HubViaDialog $root $proc $hwnd $hubAFile
        $renderText = Wait-Text $root $NeedleRender 12
        $note += "renderA=[$renderText]"
        if ($null -eq $renderText) { throw "grid rendering label not found after hub A open" }
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-03-gridA.png") } catch {}

        # Break A's save destination, then Play -> dirty=true.
        Move-Item $hubAFile $stashA -Force
        New-Item -ItemType Directory -Path $hubAFile | Out-Null
        [void][Win32F1]::SetForegroundWindow($hwnd)
        $tile = Find-TileRect $root
        if ($null -eq $tile) { throw "grid tile image not found via UIA" }
        Mouse-Click ([int]($tile.X + $tile.Width / 2)) ([int]($tile.Y + $tile.Height / 2))
        Start-Sleep -Milliseconds 1000
        if (-not (Invoke-ButtonByName $root $BtnPlay)) { throw "play button not invoked" }
        $unsavedText = Wait-Text $root $NeedleUnsaved 10
        $dirtyConfirmed = ($null -ne $unsavedText)
        $note += "dirtyConfirmed=$dirtyConfirmed unsavedStatus=[$unsavedText]"
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-04-play-failed.png") } catch {}
        if (-not $dirtyConfirmed) {
            $appFail = $true
            $note += "APP: Play under broken save did not leave a visible-but-unsaved increment"
            throw "dirty not confirmed (app assertion)"
        }
        $null = Dismiss-ErrorDialog $root
        Start-Sleep -Milliseconds 500

        # Attempt switch to hub B: flush of A must fail and refuse.
        Open-HubViaDialog $root $proc $hwnd $hubBFile
        $flushDialog = Wait-Text $root $NeedleFlushDialog 10
        $flushStatus = $null
        try { $flushStatus = Test-TextPresent $root $NeedleFlushStatus } catch {}
        $proc.Refresh()
        $alive = -not $proc.HasExited
        $visible = [Win32F1]::IsWindowVisible($hwnd)
        $stillGrid = $null
        try { $stillGrid = Test-TextPresent $root $NeedleRender } catch {}
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-05-flush-refused.png") } catch {}
        $refusedOk = $alive -and $visible -and ($null -ne $flushDialog) -and ($null -ne $stillGrid)
        $note += "afterRefusedSwitch alive=$alive visible=$visible flushDialog=[$flushDialog] flushStatus=[$flushStatus] stillGridA=[$stillGrid] refusedOk=$refusedOk"
        if (-not $refusedOk) {
            $appFail = $true
            $note += "APP: flush-before-switch did not refuse with one dialog while staying on hub A"
            throw "flush refusal assertion failed (app assertion)"
        }
        $null = Dismiss-ErrorDialog $root
        Start-Sleep -Milliseconds 500

        # Fix A's writability and retry: flush persists A's increment, B opens.
        if (Test-Path $hubAFile) { Remove-Item $hubAFile -Recurse -Force }
        Move-Item $stashA $hubAFile -Force
        Open-HubViaDialog $root $proc $hwnd $hubBFile
        $openedB = Wait-Text $root "hub opened: $hubBFile" 12
        $note += "openedBStatus=[$openedB]"
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-06-after-switch.png") } catch {}
        $hubATimesPlayed = Read-TimesPlayed $hubAFile
        $note += "hubATimesPlayedAfterFlush=$hubATimesPlayed"
        if ($null -eq $openedB) {
            $appFail = $true
            $note += "APP: retry open of hub B did not succeed after fixing A"
            throw "switch retry assertion failed (app assertion)"
        }
        if ($hubATimesPlayed -lt 1) {
            $appFail = $true
            $note += "APP: flush did not persist hub A increment before switch"
            throw "flush persistence assertion failed (app assertion)"
        }

        # Clean close (hub B clean) exits.
        $clickInfo = Click-CloseX $hwnd
        $note += "cleanClose: $clickInfo"
        $exitedAfterClose = Wait-Exited $proc 10
        $note += "exitedAfterCleanClose=$exitedAfterClose"
        if (-not $exitedAfterClose) {
            $appFail = $true
            $note += "APP: clean close after switch did not exit"
            throw "clean close assertion failed (app assertion)"
        }

        if ($appFail) { $outcome = 'APP_FAIL' } else { $outcome = 'PASS' }
    } catch {
        $note += "EXCEPTION: $_"
        if ($appFail) { $outcome = 'APP_FAIL' } else { $outcome = 'AUTO_FAIL' }
    } finally {
        $env:PORTABLE_EXECUTABLE_DIR = $prevPortable
        if ($proc) {
            try {
                $proc.Refresh()
                if (-not $proc.HasExited) {
                    $note += "cleanup: killing pid $($proc.Id)"
                    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
                    Start-Sleep -Milliseconds 500
                }
            } catch {}
        }
        try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
        Start-Sleep -Milliseconds 400
        if ((Test-Path $stashA) -and (Test-Path $hubAFile)) {
            try { Remove-Item $hubAFile -Recurse -Force; Move-Item $stashA $hubAFile -Force } catch {}
        }
    }
    $counts[$outcome]++
    $entry = [ordered]@{
        trial = $trial; outcome = $outcome
        dirtyConfirmed = $dirtyConfirmed
        flushDialog = $flushDialog; flushStatus = $flushStatus
        refusedOk = $refusedOk
        hubATimesPlayedAfterFlush = $hubATimesPlayed
        exitedAfterCleanClose = $exitedAfterClose
        notes = ($note -join '; ')
    }
    $line = $entry | ConvertTo-Json -Compress
    Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
    Write-Output $line
    Start-Sleep -Seconds 1
}

$env:PORTABLE_EXECUTABLE_DIR = $prevPortable
$origShaAfter = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
Write-Output "SUMMARY pass=$($counts.PASS) appFail=$($counts.APP_FAIL) autoFail=$($counts.AUTO_FAIL) origSpikeShaUnchanged=$($origShaAfter -eq $origSha) origSpikeShaAfter=$origShaAfter"
