# Task 2 (Phase 2 MVP shell): GUI smoke for the shell frame
# (apps/vha-desktop). Adapted from task1-fork-trials.ps1 in this folder.
# Flow: launch -> header buttons ready -> screenshot 02-shell-frame.png
#   -> click Settings button -> Settings placeholder visible
#   -> screenshot 02-shell-settings.png
#   -> click New Hub button -> Wizard placeholder visible
#   -> close via X in clean state (not dirty) -> process exits.
# Japanese button/label names are built from codepoints so the script is
# encoding-safe under Windows PowerShell 5.1.
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)                    # open hub
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)                            # new hub
$BtnSettings = JP @(0x8A2D,0x5B9A)                                          # settings
$PhSettings  = JP @(0x8A2D,0x5B9A,0x753B,0x9762,0xFF08,0x30D7,0x30EC,0x30FC,0x30B9,0x30DB,0x30EB,0x30C0,0x30FC,0xFF09)
$PhWizard    = JP @(0x65B0,0x898F,0x30CF,0x30D6,0x753B,0x9762,0xFF08,0x30D7,0x30EC,0x30FC,0x30B9,0x30DB,0x30EB,0x30C0,0x30FC,0xFF09)

$AppDir = Split-Path $PSScriptRoot -Parent
$Exe = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$ShotFrame = Join-Path $PSScriptRoot '02-shell-frame.png'
$ShotSettings = Join-Path $PSScriptRoot '02-shell-settings.png'
$WindowTitle = 'Video Hub App 3'

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT2 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T2 {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT2 rect);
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

function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT2
    [void][Win32T2]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    [void][Win32T2]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 150
    [Win32T2]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [Win32T2]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

$note = @()
$pass = $false
$proc = $null
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }
    $proc = Start-Process -FilePath $Exe -PassThru
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $proc.Refresh()
        if ($proc.MainWindowTitle -eq $WindowTitle) { $hwnd = $proc.MainWindowHandle }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
    $note += "hwnd=$hwnd pid=$($proc.Id)"

    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $ready = $false
    for ($i = 0; $i -lt 40 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 250
        try { $ready = Test-ButtonsReady $root } catch {}
    }
    if (-not $ready) { throw "header buttons not ready" }
    $btnNames = @()
    foreach ($b in (Get-Buttons $root)) { $btnNames += $b.Current.Name }
    $note += "buttons=[$($btnNames -join ' | ')]"

    Save-FullScreenshot $ShotFrame
    $note += "frameShot=$ShotFrame"

    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "settings button not invoked" }
    Start-Sleep -Milliseconds 700
    $settingsText = Test-TextPresent $root $PhSettings
    $note += "settingsPlaceholder=[$settingsText]"
    if ($null -eq $settingsText) { throw "settings placeholder not visible" }
    Save-FullScreenshot $ShotSettings
    $note += "settingsShot=$ShotSettings"

    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "wizard button not invoked" }
    Start-Sleep -Milliseconds 700
    $wizardText = Test-TextPresent $root $PhWizard
    $note += "wizardPlaceholder=[$wizardText]"
    if ($null -eq $wizardText) { throw "wizard placeholder not visible" }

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
Write-Output "SUMMARY pass=$pass frameShot=$ShotFrame settingsShot=$ShotSettings"
if ($pass) { exit 0 } else { exit 1 }
