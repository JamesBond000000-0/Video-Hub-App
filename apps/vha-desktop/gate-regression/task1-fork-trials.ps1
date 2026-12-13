# Task 1 (Phase 2 fork gate): 20-trial idle-determinism GUI verification for
# the vendored dioxus-desktop close-veto prototype (apps/vha-desktop).
# Adapted from tools/dioxus-spike/gate-regression/task1-gui-trials.ps1
# (trial logic unchanged; only paths, window title, button matching by
# ASCII label, and the marker content check were adjusted).
# Per trial: launch -> Make dirty -> Break save dir -> X -> idle 3s (no input)
#   -> assert process alive, IsWindowVisible(stored hwnd), error text present
#   -> screenshot (full screen, no ShowWindow/restore before assertion)
#   -> Fix save dir -> X -> process exits, spike-state.json recreated.
# Buttons are activated by UIA InvokePattern matched by exact ASCII label:
#   "Make dirty", "Break save dir", "Fix save dir". Button names are logged.
# Trial count defaults to 20; set $env:FORK_GATE_TRIALS for a shorter smoke run.
$ErrorActionPreference = 'Continue'

$AppDir = Split-Path $PSScriptRoot -Parent
$Exe = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir = Join-Path $PSScriptRoot 'task1-out'
$ShotDir = Join-Path $OutDir 'task1-shots'
$StateFile = Join-Path $env:TEMP 'opencode\fork-gate-out\spike-state.json'
$ResultsJsonl = Join-Path $OutDir 'task1-fork-trial-results.jsonl'
$WindowTitle = 'VHA Fork Gate Prototype'
$Trials = if ($env:FORK_GATE_TRIALS) { [int]$env:FORK_GATE_TRIALS } else { 20 }
New-Item -ItemType Directory -Force -Path $ShotDir | Out-Null
if (Test-Path $ResultsJsonl) { Remove-Item $ResultsJsonl -Force }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T1 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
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
        if ($b.Current.Name -eq $name) {
            $inv = $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
            $inv.Invoke()
            return $true
        }
    }
    return $false
}

function Test-ButtonsReady($root) {
    $names = @()
    foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
    return ($names -contains 'Make dirty') -and ($names -contains 'Break save dir') -and ($names -contains 'Fix save dir')
}

function Test-ErrorTextPresent($root) {
    # The prototype renders "close error: {e}" in the status <p> on save failure.
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) {
        try {
            $n = $el.Current.Name
            if ($n -and $n -like '*close error*') { return $n }
        } catch {}
    }
    return $null
}

function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT
    [void][Win32T1]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    [void][Win32T1]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 150
    [Win32T1]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [Win32T1]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

$passCount = 0; $failCount = 0

for ($trial = 1; $trial -le $Trials; $trial++) {
    $t0 = Get-Date
    $note = @()
    $visibleAfterIdle = $null; $aliveAfterX = $null; $errorText = $null
    $exitedAfterFix = $null; $stateRecreated = $null
    $proc = $null; $hwnd = [IntPtr]::Zero
    $pass = $false
    $shotPath = Join-Path $ShotDir ("trial{0:D2}-idle.png" -f $trial)
    try {
        if (Test-Path $StateFile) { Remove-Item $StateFile -Force }
        $proc = Start-Process -FilePath $Exe -PassThru
        # NOTE: MainWindowHandle momentarily points at tao's tiny event-target
        # window (18x18 @0,0) before the real window appears; poll for the
        # title so the stored handle is the real window.
        for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
            Start-Sleep -Milliseconds 250
            $proc.Refresh()
            if ($proc.MainWindowTitle -eq $WindowTitle) { $hwnd = $proc.MainWindowHandle }
        }
        if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle" }
        $note += "hwnd=$hwnd pid=$($proc.Id)"

        $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
        $ready = $false
        for ($i = 0; $i -lt 40 -and -not $ready; $i++) {
            Start-Sleep -Milliseconds 250
            try { $ready = Test-ButtonsReady $root } catch {}
        }
        if (-not $ready) { throw "buttons not ready" }
        $btnNames = @()
        foreach ($b in (Get-Buttons $root)) { $btnNames += $b.Current.Name }
        $note += "buttons=[$($btnNames -join ' | ')]"

        if (-not (Invoke-ButtonByName $root 'Make dirty')) { throw "dirty button not invoked" }
        Start-Sleep -Milliseconds 400
        if (-not (Invoke-ButtonByName $root 'Break save dir')) { throw "break button not invoked" }
        Start-Sleep -Milliseconds 400

        $clickInfo = Click-CloseX $hwnd
        $note += "close1: $clickInfo"

        # Idle 3s with NO input to the app (no ShowWindow / SetForegroundWindow).
        Start-Sleep -Seconds 3

        $proc.Refresh()
        $aliveAfterX = -not $proc.HasExited
        $visibleAfterIdle = [Win32T1]::IsWindowVisible($hwnd)
        try { Save-FullScreenshot $shotPath } catch { $note += "screenshot failed: $_" }
        try { $errorText = Test-ErrorTextPresent $root } catch { $errorText = $null }
        $note += "aliveAfterX=$aliveAfterX visibleAfterIdle=$visibleAfterIdle errorText=[$errorText] shot=$shotPath"

        $idleOk = $aliveAfterX -and $visibleAfterIdle -and ($null -ne $errorText)

        $fixed = $false
        try { $fixed = Invoke-ButtonByName $root 'Fix save dir' } catch { $note += "fix invoke err: $_" }
        $note += "fixInvoked=$fixed"
        Start-Sleep -Milliseconds 400
        if ($visibleAfterIdle) {
            $clickInfo2 = Click-CloseX $hwnd
            $note += "close2: $clickInfo2"
        } else {
            $note += "window not visible; skipping X click (would hit whatever is behind)"
        }
        $exitedAfterFix = $false
        for ($i = 0; $i -lt 40; $i++) {
            $proc.Refresh()
            if ($proc.HasExited) { $exitedAfterFix = $true; break }
            Start-Sleep -Milliseconds 250
        }
        $stateRecreated = (Test-Path $StateFile)
        $stateContent = ''
        if ($stateRecreated) { try { $stateContent = Get-Content $StateFile -Raw } catch {} }
        $note += "exitedAfterFix=$exitedAfterFix stateRecreated=$stateRecreated stateContent=[$stateContent]"

        $pass = $idleOk -and $exitedAfterFix -and $stateRecreated -and ($stateContent -like '*fork-gate-close-save*')
    } catch {
        $note += "EXCEPTION: $_"
        $pass = $false
    } finally {
        if ($proc) {
            try {
                $proc.Refresh()
                if (-not $proc.HasExited) {
                    $note += "cleanup: killing pid $($proc.Id)"
                    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
                }
            } catch {}
        }
    }

    $dur = ((Get-Date) - $t0).TotalSeconds.ToString('0.0')
    $entry = [ordered]@{
        trial = $trial; pass = [bool]$pass
        aliveAfterX = $aliveAfterX; visibleAfterIdle = $visibleAfterIdle
        errorTextPresent = ($null -ne $errorText); errorText = $errorText
        exitedAfterFix = $exitedAfterFix; stateRecreated = $stateRecreated
        durationSec = [double]$dur; notes = ($note -join '; ')
    }
    $line = $entry | ConvertTo-Json -Compress
    Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
    Write-Output $line
    if ($pass) { $passCount++ } else { $failCount++ }
}

Write-Output "SUMMARY pass=$passCount fail=$failCount"
