# Task 4 (Phase 2 MVP shell): GUI smoke for hub open + home grid/details.
# Adapted from task2-shell-smoke.ps1 (UIAutomation pattern).
# Flow: launch -> screenshot task4-01-start -> click open-hub ->
#   native file dialog (screenshot task4-02-dialog) -> type the task4
#   hub COPY path + Enter -> wait for "rendering 0..1 of 1" ->
#   screenshot task4-03-grid -> hover tile -> task4-04-hover ->
#   click tile -> details (1920x1080) -> screenshot task4-05-details ->
#   click Play (OS default player may launch; screenshot task4-06-played;
#   player window closed after) -> verify copy hub timesPlayed>=1 and
#   spike ORIGINAL hub SHA-256 unchanged -> close app.
# Japanese names built from codepoints (PS 5.1 encoding-safe).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPlay     = JP @(0x518D,0x751F)  # play
$NeedleRender = 'rendering 0..1 of 1'
$NeedleRes    = '1920' + [char]0xD7 + '1080'

$AppDir = Split-Path $PSScriptRoot -Parent
$Exe = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$HubCopyDir = Join-Path $env:TEMP 'opencode\task4-hub'
$HubCopy = Join-Path $HubCopyDir 'gerrardon.vha2'
$SpikeHub = Join-Path $env:TEMP 'opencode\dioxus-spike-hub\gerrardon.vha2'
$Shot01 = Join-Path $PSScriptRoot 'task4-01-start.png'
$Shot02 = Join-Path $PSScriptRoot 'task4-02-dialog.png'
$Shot03 = Join-Path $PSScriptRoot 'task4-03-grid.png'
$Shot04 = Join-Path $PSScriptRoot 'task4-04-hover.png'
$Shot05 = Join-Path $PSScriptRoot 'task4-05-details.png'
$Shot06 = Join-Path $PSScriptRoot 'task4-06-played.png'
$WindowTitle = 'Video Hub App 3'

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT4 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T4 {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT4 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, UIntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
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

function Test-ButtonsReady($root) {
    $names = @()
    foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
    return ($names -contains $BtnHome) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings)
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

function Find-TileRect($root) {
    # The grid tile image: first Image/ImageControl descendant with a
    # sizeable bounding rect inside the window.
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

function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T4]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}

function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32T4]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T4]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}

function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT4
    [void][Win32T4]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

function Get-TopLevelWindows {
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $kids = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
    $list = @()
    foreach ($k in $kids) {
        try { $list += [pscustomobject]@{ Handle = $k.Current.NativeWindowHandle; Name = $k.Current.Name } } catch {}
    }
    return $list
}

$note = @()
$pass = $false
$proc = $null
$playerHandle = [IntPtr]::Zero
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }
    if (-not (Test-Path $HubCopy)) { throw "hub copy not found: $HubCopy" }
    $origShaBefore = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
    $note += "origShaBefore=$origShaBefore"
    $windowsBefore = @(Get-TopLevelWindows | ForEach-Object { $_.Handle })

    $proc = Start-Process -FilePath $Exe -PassThru
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $proc.Refresh()
        if ($proc.MainWindowTitle -eq $WindowTitle) { $hwnd = $proc.MainWindowHandle }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
    $note += "hwnd=$hwnd pid=$($proc.Id)"

    [void][Win32T4]::SetForegroundWindow($hwnd)
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $ready = $false
    $lastErr = ''
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
            $ready = Test-ButtonsReady $root
        } catch { $lastErr = "$_" }
    }
    if (-not $ready) {
        $namesNow = @()
        try { foreach ($b in (Get-Buttons $root)) { $namesNow += $b.Current.Name } } catch { $lastErr = "$_" }
        throw "header buttons not ready (lastErr=[$lastErr] names=[$($namesNow -join ' | ')])"
    }
    [void][Win32T4]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 400
    Save-FullScreenshot $Shot01
    $note += "shot01=$Shot01"

    # Open hub -> native file dialog.
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub button not invoked" }
    Start-Sleep -Milliseconds 1500
    $fg = [Win32T4]::GetForegroundWindow()
    $note += "fgAfterOpenClick=$fg (main=$hwnd)"
    Save-FullScreenshot $Shot02
    $note += "shot02=$Shot02"
    # Type the hub copy path into the dialog filename field and Enter.
    [System.Windows.Forms.SendKeys]::SendWait($HubCopy)
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 2500

    $renderText = $null
    for ($i = 0; $i -lt 20 -and $null -eq $renderText; $i++) {
        try { $renderText = Test-TextPresent $root $NeedleRender } catch {}
        if ($null -eq $renderText) { Start-Sleep -Milliseconds 400 }
    }
    $note += "renderText=[$renderText]"
    if ($null -eq $renderText) { throw "grid rendering label not found" }
    Save-FullScreenshot $Shot03
    $note += "shot03=$Shot03"

    # Hover the tile (right-of-center so scrub, if active, shifts frames).
    $tile = Find-TileRect $root
    if ($null -eq $tile) { throw "grid tile image not found via UIA" }
    $note += "tileRect=($([int]$tile.X),$([int]$tile.Y)) $([int]$tile.Width)x$([int]$tile.Height)"
    Mouse-Move ([int]($tile.X + $tile.Width * 0.7)) ([int]($tile.Y + $tile.Height / 2))
    Start-Sleep -Milliseconds 800
    Save-FullScreenshot $Shot04
    $note += "shot04=$Shot04"

    # Single click selects -> details pane.
    Mouse-Click ([int]($tile.X + $tile.Width / 2)) ([int]($tile.Y + $tile.Height / 2))
    Start-Sleep -Milliseconds 900
    $resText = Test-TextPresent $root $NeedleRes
    $note += "detailsRes=[$resText]"
    if ($null -eq $resText) { throw "details resolution not visible after click" }
    Save-FullScreenshot $Shot05
    $note += "shot05=$Shot05"

    # Play via details button (default player may launch; acceptable).
    $windowsPrePlay = @(Get-TopLevelWindows | ForEach-Object { $_.Handle })
    if (-not (Invoke-ButtonByName $root $BtnPlay)) { throw "play button not invoked" }
    Start-Sleep -Milliseconds 3500
    Save-FullScreenshot $Shot06
    $note += "shot06=$Shot06"
    $newWindows = Get-TopLevelWindows | Where-Object { $windowsPrePlay -notcontains $_.Handle }
    foreach ($w in $newWindows) {
        $note += "newWindowAfterPlay handle=$($w.Handle) name=[$($w.Name)]"
        if ($w.Handle -ne 0 -and $w.Handle -ne $hwnd) {
            $playerHandle = [IntPtr]$w.Handle
            [void][Win32T4]::PostMessage([IntPtr]$w.Handle, 0x0010, [UIntPtr]::Zero, [IntPtr]::Zero)  # WM_CLOSE
        }
    }
    Start-Sleep -Milliseconds 1200

    # Verify copy hub incremented + original unchanged.
    Start-Sleep -Milliseconds 500
    $copyJson = Get-Content $HubCopy -Raw | ConvertFrom-Json
    $timesPlayed = $copyJson.images[0].timesPlayed
    $note += "copyTimesPlayed=$timesPlayed lastPlayed=$($copyJson.images[0].lastPlayed)"
    $origShaAfter = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
    $note += "origShaAfter=$origShaAfter unchanged=$($origShaAfter -eq $origShaBefore)"
    if ($origShaAfter -ne $origShaBefore) { throw "ORIGINAL spike hub SHA changed!" }
    if ($timesPlayed -lt 1) { throw "copy hub timesPlayed not incremented" }

    $clickInfo = Click-CloseX $hwnd
    $note += "close: $clickInfo"
    $exited = $false
    for ($i = 0; $i -lt 40; $i++) {
        $proc.Refresh()
        if ($proc.HasExited) { $exited = $true; break }
        Start-Sleep -Milliseconds 250
    }
    $note += "exitedAfterCleanClose=$exited"
    if (-not $exited) { throw "process did not exit after clean close" }

    $pass = $true
} catch {
    $note += "EXCEPTION: $_"
    $pass = $false
} finally {
    if ($playerHandle -ne [IntPtr]::Zero) {
        try { [void][Win32T4]::PostMessage($playerHandle, 0x0010, [UIntPtr]::Zero, [IntPtr]::Zero) } catch {}
    }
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

Write-Output ($note -join '; ')
Write-Output "SUMMARY pass=$pass"
if ($pass) { exit 0 } else { exit 1 }
