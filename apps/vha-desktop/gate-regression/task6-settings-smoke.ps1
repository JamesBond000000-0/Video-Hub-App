# Task 6 (Phase 2 MVP shell): GUI proof for the settings screen +
# save-on-change. Flow: copy visual-check2/portable/settings.json
# into %TEMP%\opencode\dioxus-settings-test\ (the original is never
# written) -> launch with PORTABLE_EXECUTABLE_DIR pointing there ->
# open Settings -> change language (ja->en) + screenshot size
# (288->360) + dark mode ON -> close cleanly -> verify the TEMP
# settings.json carries the changed keys AND preserved untouched
# keys (shortcuts/vhaFileHistory/etc.), and the ORIGINAL file's SHA
# is unchanged.
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnSettings = JP @(0x8A2D,0x5B9A)
$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OrigFile = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
$TestDir  = Join-Path $env:TEMP 'opencode\dioxus-settings-test'
$TestFile = Join-Path $TestDir 'settings.json'
$WindowTitle = 'Video Hub App 3'
$TargetLanguage = 'en'
$TargetSize = '360'

function Shot([string]$name) { return (Join-Path $PSScriptRoot $name) }
$Shot01 = Shot 'task6-01-settings-before.png'
$Shot02 = Shot 'task6-02-settings-dark.png'

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT6 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T6 {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT6 rect);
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

function Find-ByName($root, [string]$name, $controlType) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, $controlType)
    $els = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
    foreach ($el in $els) { if ($el.Current.Name -eq $name) { return $el } }
    return $null
}

function Invoke-ButtonByName($root, [string]$name) {
    $el = Find-ByName $root $name ([System.Windows.Automation.ControlType]::Button)
    if ($null -eq $el) { return $false }
    $el.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    return $true
}

function Read-TestSettings {
    try { return (Get-Content $TestFile -Raw | ConvertFrom-Json) } catch { return $null }
}

# Try the enrollment-agnostic ways to set a native <select> in
# WebView2, verifying against the persisted settings file after
# each attempt (save-on-change writes immediately, so a method
# only counts when it actually fired the change handler).
# ValuePattern.SetValue alone is known NOT to fire `change` here.
function Set-ComboBoxValue($root, [string]$ariaName, [string]$value, [string]$optionText, [int]$targetIndex, [int]$currentIndex, [scriptblock]$probe) {
    $combo = Find-ByName $root $ariaName ([System.Windows.Automation.ControlType]::ComboBox)
    if ($null -eq $combo) { return "notfound" }
    $attempts = @()
    # 1) ValuePattern
    try {
        $combo.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($value)
        $attempts += "valuepattern"
        $j = Wait-SettingsField $probe 3
        if ($null -ne $j -and (& $probe $j)) { return ($attempts -join '+') }
    } catch { }
    # 2) Expand + select the option item
    try {
        $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
        Start-Sleep -Milliseconds 800
        $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
        $items = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $picked = $null
        foreach ($it in $items) {
            try {
                if ($it.Current.Name -eq $optionText -or $it.Current.Name -eq $value) {
                    try { $it.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select(); $picked = "expand-select" }
                    catch { $it.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); $picked = "expand-invoke" }
                    break
                }
            } catch {}
        }
        try { $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Collapse() } catch {}
        if ($null -ne $picked) {
            $attempts += $picked
            $j = Wait-SettingsField $probe 3
            if ($null -ne $j -and (& $probe $j)) { return ($attempts -join '+') }
        } else { $attempts += "expand-noitem" }
    } catch { $attempts += "expand-error" }
    # 3) Keyboard: focus, arrow from current index to target (closed select)
    try {
        $combo.SetFocus()
        Start-Sleep -Milliseconds 400
        $delta = $targetIndex - $currentIndex
        if ($delta -gt 0) { for ($i = 0; $i -lt $delta; $i++) { [System.Windows.Forms.SendKeys]::SendWait('{DOWN}'); Start-Sleep -Milliseconds 200 } }
        elseif ($delta -lt 0) { for ($i = 0; $i -lt (-$delta); $i++) { [System.Windows.Forms.SendKeys]::SendWait('{UP}'); Start-Sleep -Milliseconds 200 } }
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        $attempts += "keyboard"
        $j = Wait-SettingsField $probe 3
        if ($null -ne $j -and (& $probe $j)) { return ($attempts -join '+') }
    } catch { $attempts += "keyboard-error" }
    return ("failed:" + ($attempts -join '+'))
}

function Wait-SettingsField([scriptblock]$probe, [int]$seconds = 10) {
    for ($i = 0; $i -lt ($seconds * 2); $i++) {
        $j = Read-TestSettings
        if ($null -ne $j -and (& $probe $j)) { return $j }
        Start-Sleep -Milliseconds 500
    }
    return (Read-TestSettings)
}

function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T6]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32T6]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T6]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT6
    [void][Win32T6]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

$note = @()
$pass = $false
$proc = $null
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }
    if (-not (Test-Path $OrigFile)) { throw "source settings not found: $OrigFile" }
    $origShaBefore = (Get-FileHash $OrigFile -Algorithm SHA256).Hash
    $origJson = Get-Content $OrigFile -Raw | ConvertFrom-Json
    $note += "origShaBefore=$origShaBefore origLanguage=$($origJson.appState.language) origSize=$($origJson.wizardOptions.screenshotSizeForImport) origDark=$($origJson.buttonSettings.darkMode.toggled)"

    if (Test-Path $TestDir) { Remove-Item $TestDir -Recurse -Force }
    New-Item -ItemType Directory -Path $TestDir | Out-Null
    Copy-Item $OrigFile $TestFile
    $note += "tempCopySha=$((Get-FileHash $TestFile -Algorithm SHA256).Hash) copyMatchesOrig=$((Get-FileHash $TestFile -Algorithm SHA256).Hash -eq $origShaBefore)"

    $env:PORTABLE_EXECUTABLE_DIR = $TestDir
    $proc = Start-Process -FilePath $Exe -PassThru
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $proc.Refresh()
        if ($proc.MainWindowTitle -eq $WindowTitle) { $hwnd = $proc.MainWindowHandle }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
    $note += "hwnd=$hwnd pid=$($proc.Id)"
    [void][Win32T6]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 1500
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)

    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "settings button not invoked" }
    Start-Sleep -Milliseconds 1800
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    Save-FullScreenshot $Shot01
    $note += "shot01=$Shot01"

    # Language: ja is index 12 in LANGUAGES order; en is index 0.
    $how = Set-ComboBoxValue $root 'language' $TargetLanguage $TargetLanguage 0 12 { param($s) $s.appState.language -eq $TargetLanguage }
    $note += "languageSetHow=$how"
    $j = Wait-SettingsField { param($s) $s.appState.language -eq $TargetLanguage }
    $note += "languageAfter=$($j.appState.language)"
    if ($j.appState.language -ne $TargetLanguage) { throw "language change did not persist (how=$how)" }

    # Screenshot size: 288 is index 2; 360 is index 3.
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $how2 = Set-ComboBoxValue $root 'screenshot size' $TargetSize '360px' 3 2 { param($s) [int]$s.wizardOptions.screenshotSizeForImport -eq 360 }
    $note += "sizeSetHow=$how2"
    $j = Wait-SettingsField { param($s) [int]$s.wizardOptions.screenshotSizeForImport -eq 360 }
    $note += "sizeAfter=$($j.wizardOptions.screenshotSizeForImport)"
    if ([int]$j.wizardOptions.screenshotSizeForImport -ne 360) { throw "screenshot size change did not persist (how=$how2)" }

    # Dark mode ON via the checkbox toggle pattern (fallback: click).
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $cb = Find-ByName $root 'dark mode' ([System.Windows.Automation.ControlType]::CheckBox)
    if ($null -eq $cb) { throw "dark mode checkbox not found" }
    $stateBefore = $cb.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState
    $note += "darkToggleBefore=$stateBefore"
    try {
        $cb.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
        $note += "darkHow=togglepattern"
    } catch {
        $rect = $cb.Current.BoundingRectangle
        Mouse-Click ([int]($rect.X + $rect.Width / 2)) ([int]($rect.Y + $rect.Height / 2))
        $note += "darkHow=click"
    }
    $j = Wait-SettingsField { param($s) $s.buttonSettings.darkMode.toggled -eq $true }
    $note += "darkAfter=$($j.buttonSettings.darkMode.toggled)"
    if ($j.buttonSettings.darkMode.toggled -ne $true) { throw "dark mode change did not persist" }
    Start-Sleep -Milliseconds 1200
    [void][Win32T6]::SetForegroundWindow($hwnd)
    Save-FullScreenshot $Shot02
    $note += "shot02=$Shot02 (dark theme expected)"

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

    # --- File verification on the TEMP copy ---
    $final = Get-Content $TestFile -Raw | ConvertFrom-Json
    $checks = @()
    $checks += "language=$($final.appState.language) ok=$($final.appState.language -eq 'en')"
    $checks += "size=$($final.wizardOptions.screenshotSizeForImport) ok=$([int]$final.wizardOptions.screenshotSizeForImport -eq 360)"
    $checks += "dark=$($final.buttonSettings.darkMode.toggled) ok=$($final.buttonSettings.darkMode.toggled -eq $true)"
    $topKeys = @($final.PSObject.Properties.Name)
    $note += "tempTopKeys=$($topKeys -join ',')"
    foreach ($k in @('appState','buttonSettings','shortcuts','vhaFileHistory','wizardOptions')) {
        $checks += "topKey.$k present=$($topKeys -contains $k)"
    }
    # Untouched preservation spot checks vs the original.
    $checks += "shortcuts.d=$($final.shortcuts.d) ok=$($final.shortcuts.d -eq $origJson.shortcuts.d)"
    $checks += "shortcuts.b=$($final.shortcuts.b) ok=$($final.shortcuts.b -eq $origJson.shortcuts.b)"
    $checks += "buttonCount orig=$(@($origJson.buttonSettings.PSObject.Properties).Count) final=$(@($final.buttonSettings.PSObject.Properties).Count)"
    $checks += "darkMode.hidden=$($final.buttonSettings.darkMode.hidden) ok=$($final.buttonSettings.darkMode.hidden -eq $origJson.buttonSettings.darkMode.hidden)"
    $checks += "appState.currentSort ok=$($final.appState.currentSort -eq $origJson.appState.currentSort) ($($final.appState.currentSort))"
    $checks += "appState.port ok=$($final.appState.port -eq $origJson.appState.port) ($($final.appState.port))"
    $checks += "wizard.ssConstant ok=$($final.wizardOptions.ssConstant -eq $origJson.wizardOptions.ssConstant) ($($final.wizardOptions.ssConstant))"
    $checks += "wizard.clipHeight ok=$($final.wizardOptions.clipHeight -eq $origJson.wizardOptions.clipHeight) ($($final.wizardOptions.clipHeight))"
    $histOrig = ($origJson.vhaFileHistory | ConvertTo-Json -Depth 6 -Compress)
    $histFinal = ($final.vhaFileHistory | ConvertTo-Json -Depth 6 -Compress)
    $checks += "vhaFileHistoryPreserved=$($histOrig -eq $histFinal)"
    $note += ($checks -join '; ')

    $origShaAfter = (Get-FileHash $OrigFile -Algorithm SHA256).Hash
    $note += "origShaAfter=$origShaAfter unchanged=$($origShaAfter -eq $origShaBefore)"
    if ($origShaAfter -ne $origShaBefore) { throw "ORIGINAL settings.json SHA changed!" }
    if ($final.appState.language -ne 'en') { throw "final language mismatch" }
    if ([int]$final.wizardOptions.screenshotSizeForImport -ne 360) { throw "final size mismatch" }
    if ($final.buttonSettings.darkMode.toggled -ne $true) { throw "final dark mismatch" }
    if ($final.shortcuts.d -ne $origJson.shortcuts.d) { throw "shortcuts mangled" }
    if ($histOrig -ne $histFinal) { throw "vhaFileHistory mangled" }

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
Write-Output "SUMMARY pass=$pass"
if ($pass) { exit 0 } else { exit 1 }
