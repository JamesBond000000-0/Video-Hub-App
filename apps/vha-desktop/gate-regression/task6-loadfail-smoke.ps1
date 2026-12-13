# Task 6 load-failure guard GUI proof: launch with a malformed
# settings.json in the temp portable dir -> Settings screen shows
# the load error, controls are disabled, and closing the app does
# NOT overwrite the malformed file (bytes unchanged).
$ErrorActionPreference = 'Continue'
function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }
$BtnSettings = JP @(0x8A2D,0x5B9A)
$AppDir = Split-Path $PSScriptRoot -Parent
$Exe = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$TestDir = Join-Path $env:TEMP 'opencode\dioxus-settings-loadfail'
$TestFile = Join-Path $TestDir 'settings.json'
$Shot = Join-Path $PSScriptRoot 'task6-05-loadfail.png'

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT7 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T7 {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT7 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
}
"@
function Save-Shot([string]$path) {
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $vs.Width, $vs.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($vs.X, $vs.Y, 0, 0, $bmp.Size)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
function Find-El($root, [string]$name, $ct) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, $ct)
    foreach ($el in ($root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond))) {
        if ($el.Current.Name -eq $name) { return $el }
    }
    return $null
}
function Text-Present($root, [string]$needle) {
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) { try { if ($el.Current.Name -and $el.Current.Name.Contains($needle)) { return $el.Current.Name } } catch {} }
    return $null
}

$note = @()
$proc = $null
try {
    if (Test-Path $TestDir) { Remove-Item $TestDir -Recurse -Force }
    New-Item -ItemType Directory -Path $TestDir | Out-Null
    $bad = '{ malformed json'
    [System.IO.File]::WriteAllText($TestFile, $bad)
    $env:PORTABLE_EXECUTABLE_DIR = $TestDir
    $proc = Start-Process -FilePath $Exe -PassThru
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250; $proc.Refresh()
        if ($proc.MainWindowTitle -eq 'Video Hub App 3') { $hwnd = $proc.MainWindowHandle }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "no window" }
    [void][Win32T7]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 1800
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $btn = Find-El $root $BtnSettings ([System.Windows.Automation.ControlType]::Button)
    $btn.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1500
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $errText = Text-Present $root 'settings load failed'
    $note += "statusErr=[$errText]"
    $combo = Find-El $root 'language' ([System.Windows.Automation.ControlType]::ComboBox)
    $note += "languageComboEnabled=$($combo.Current.IsEnabled)"
    Save-Shot $Shot
    $note += "shot=$Shot"
    $r = New-Object RECT7
    [void][Win32T7]::GetWindowRect($hwnd, [ref]$r)
    [void][Win32T7]::SetCursorPos($r.Right - 24, $r.Top + 20)
    [Win32T7]::mouse_event(0x0002,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [Win32T7]::mouse_event(0x0004,0,0,0,[UIntPtr]::Zero)
    $exited = $false
    for ($i = 0; $i -lt 40; $i++) { $proc.Refresh(); if ($proc.HasExited) { $exited = $true; break }; Start-Sleep -Milliseconds 250 }
    $note += "exited=$exited"
    $after = [System.IO.File]::ReadAllText($TestFile)
    $note += "fileUnchanged=$($after -eq $bad) after=[$after]"
    if ($null -eq $combo -or $combo.Current.IsEnabled) { throw "language combo not disabled under load failure" }
    if ($after -ne $bad) { throw "malformed settings.json was overwritten!" }
    Write-Output ($note -join '; ')
    Write-Output "SUMMARY pass=True"
} catch {
    $note += "EXCEPTION: $_"
    Write-Output ($note -join '; ')
    Write-Output "SUMMARY pass=False"
    exit 1
} finally {
    if ($proc) { try { $proc.Refresh(); if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } } catch {} }
}
