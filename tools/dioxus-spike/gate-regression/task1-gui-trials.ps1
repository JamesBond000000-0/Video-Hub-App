# Task 1: 20-trial idle-determinism GUI verification for dioxus-spike reshow prototype.
# Per trial: launch -> dirty -> break save dir -> X -> idle 3s (no input)
#   -> assert process alive, IsWindowVisible(stored hwnd), error text present
#   -> screenshot (full screen, no ShowWindow/restore before assertion)
#   -> fix save dir -> X -> process exits, spike-state.json recreated.
# Buttons are activated by UIA InvokePattern in document order (controller-verified):
#   0 hub, 1 import, 2 dummy-5000, 3 make-dirty, 4 break-save-dir, 5 fix-save-dir
#   (possible scrollbar buttons may follow at the end). Button names are logged.
$ErrorActionPreference = 'Continue'

# Preserved from the SDD workspace for Phase 1B gate regression (see README.md in this
# directory). Only the path references below were adjusted; trial logic is unchanged.
$SpikeDir = Split-Path $PSScriptRoot -Parent
$Exe = Join-Path $SpikeDir 'target\debug\dioxus-spike.exe'
$OutDir = Join-Path $PSScriptRoot 'task1-out'
$ShotDir = Join-Path $OutDir 'task1-shots'
$StateFile = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-out\spike-state.json'
$ResultsJsonl = Join-Path $OutDir 'task1-trial-results.jsonl'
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

function Invoke-ButtonByIndex($root, [int]$index) {
    $btns = Get-Buttons $root
    if ($index -ge $btns.Count) { return $false }
    $inv = $btns[$index].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $inv.Invoke()
    return $true
}

function Test-ErrorTextPresent($root) {
    # The spike renders "close error: {e}" in a <p> on save failure.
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

for ($trial = 1; $trial -le 20; $trial++) {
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
        # window (18x18 @0,0) before the real "Dioxus App" window appears;
        # poll for the title so the stored handle is the real window.
        for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
            Start-Sleep -Milliseconds 250
            $proc.Refresh()
            if ($proc.MainWindowTitle -eq 'Dioxus App') { $hwnd = $proc.MainWindowHandle }
        }
        if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle" }
        $note += "hwnd=$hwnd pid=$($proc.Id)"

        $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
        $ready = $false
        for ($i = 0; $i -lt 40 -and -not $ready; $i++) {
            Start-Sleep -Milliseconds 250
            try {
                $btns = Get-Buttons $root
                if ($btns.Count -ge 6) { $ready = $true }
            } catch {}
        }
        if (-not $ready) { throw "buttons not ready" }
        $btnNames = @()
        foreach ($b in (Get-Buttons $root)) { $btnNames += $b.Current.Name }
        $note += "buttons=[$($btnNames -join ' | ')]"

        if (-not (Invoke-ButtonByIndex $root 3)) { throw "dirty button (idx3) not invoked" }
        Start-Sleep -Milliseconds 400
        if (-not (Invoke-ButtonByIndex $root 4)) { throw "break button (idx4) not invoked" }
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
        try { $fixed = Invoke-ButtonByIndex $root 5 } catch { $note += "fix invoke err: $_" }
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

        $pass = $idleOk -and $exitedAfterFix -and $stateRecreated -and ($stateContent -like '*spike-close-save*')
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
