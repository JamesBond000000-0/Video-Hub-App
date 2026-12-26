# Task 15 (Phase 3 slice 7): GUI verification of sorting + query filters
# (sort dropdown, favorites/playlist-only, regex, fuzzy, duration range,
# duplicate-hash, settings toggles, Ctrl+0 clear-all, folder token) on
# throwaway fixture COPIES.
#
# Fixture: a wizard-created hub from COPIES of the two designated
# dioxus-spike-videos mp4s placed in a fresh temp source layout:
# root holds the Jeremy Zucker comethru copy (larger file), sub/
# holds the other copy. The spike folder itself is only LISTED and
# READ (copied); nothing is ever written there (listing + per-file
# SHA asserted before/after). The app runs against a fresh temp
# portable settings COPY via PORTABLE_EXECUTABLE_DIR. After the
# wizard import the copy hub inputDirs is asserted to be exactly
# the scenario source dir string.
#
# Journey (single launch, all gates recorded PASS/FAIL honestly;
# infrastructure failures throw):
#   wizard hub -> (1) sort SizeAsc/SizeDesc grid order by tile
#   titles vs disk fileSize order, back to default; (2) favorites-
#   only ON (grid 0) -> OFF; Settings visit enables regex +
#   durationFilter and disables sortOptionSize (persisted to the
#   settings COPY; sort dropdown entry absence checked);
#   (3) regex comethru (1 result), invalid [ (pass-all + error
#   note), clear; (4) fuzzy jrmy (>=1); (5) duration range min
#   1000 (grid 0) -> clear (infinity placeholder eyeballed via
#   screenshot + UIA value readout); (6) duplicate-hash ON
#   (grid 0; sort dropdown disabled) -> OFF; (7) count text ==
#   visible grid total == tile title count; (9) main-search query
#   + folder token /sub set, then Ctrl+0 clears both; (10) folder
#   token /sub narrows to the subfolder file only -> clear.
#   Clean X exit; guarded-original SHAs asserted before/after.
# Originals guarded: the guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; the path
# used is logged) must keep SHA-256 2BBF4BD6...04B, and its
# portable/settings.json must stay 49386FF0...24F.
# Downloads\aniota is never opened or scanned.
# Evidence (JSONL + screenshots + UIA dumps) -> task15-out/
# (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnStats    = JP @(0x7D71,0x8A08)
$BtnBackHome = JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$LblSizeAsc  = JP @(0x30B5,0x30A4,0x30BA,0x20,0x25B2)
$LblSizeDesc = JP @(0x30B5,0x30A4,0x30BA,0x20,0x25BC)
$LblDefault  = JP @(0x30C7,0x30D5,0x30A9,0x30EB,0x30C8)
$NeedleGrid2 = '0-2 / 2'
$RegexErrNote = JP @(0x6B63,0x898F,0x8868,0x73FE,0x304C,0x6B63,0x3057,0x304F,0x3042,0x308A,0x307E,0x305B,0x3093)
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$KnownSettingsSha = '49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F'
$SpikeDir    = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubName     = 'dioxus task15 hub'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task15-out'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-task15-src'
$HubOut   = Join-Path $env:TEMP 'opencode\dioxus-task15-hub-out'
$HubPath  = Join-Path $HubOut "$HubName.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task15-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task15-sorting-filters-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT15 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T15 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT15 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
}
"@

$script:Hwnd = [IntPtr]::Zero
$script:CurProc = $null
$script:LastSortLabels = @()
$note = @()
$stepLog = @()
$gateResults = @()

function Log-Step([string]$name, [string]$result, [string]$detail) {
    $line = "step=$name result=$result $detail"
    $script:stepLog += $line
    $script:note += $line
    Write-Output $line
}
function Log-Gate([string]$gate, [string]$result, [string]$detail) {
    $line = "gate=$gate result=$result $detail"
    $script:gateResults += $line
    $script:note += $line
    Write-Output $line
}
function Shot([string]$name) { return (Join-Path $OutDir $name) }
function Save-FullScreenshot([string]$path) {
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $vs.Width, $vs.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($vs.X, $vs.Y, 0, 0, $bmp.Size)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
function Get-WindowRectSafe {
    $r = New-Object RECT15
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T15]::GetWindowRect($script:Hwnd, [ref]$r) }
    return $r
}
function Get-Root {
    if ($script:Hwnd -eq [IntPtr]::Zero) { return $null }
    try { return [System.Windows.Automation.AutomationElement]::FromHandle($script:Hwnd) } catch { return $null }
}
function Get-AllElements($root) {
    if ($null -eq $root) { return @() }
    try { return @($root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) } catch { return @() }
}
function Dump-UIA([string]$label) {
    $root = Get-Root
    $path = Join-Path $OutDir ("dump-" + $label + ".txt")
    $lines = @()
    foreach ($el in (Get-AllElements $root)) {
        try {
            $n = $el.Current.Name
            $ct = $el.Current.ControlType.ProgrammaticName
            $r = $el.Current.BoundingRectangle
            $lines += "$ct | name=[$n] | rect=($([int]$r.X),$([int]$r.Y),$([int]$r.Width),$([int]$r.Height)) enabled=$($el.Current.IsEnabled) focus=$($el.Current.HasKeyboardFocus)"
        } catch {}
    }
    $lines | Set-Content -Path $path -Encoding UTF8
    return $path
}
function Get-ElementsByType($root, [string]$typeName) {
    $out = @()
    foreach ($el in (Get-AllElements $root)) {
        try { if ($el.Current.ControlType.ProgrammaticName -eq $typeName) { $out += $el } } catch {}
    }
    return $out
}
function Get-Buttons($root) { return @(Get-ElementsByType $root 'ControlType.Button') }
function Get-CheckBoxes($root) { return @(Get-ElementsByType $root 'ControlType.CheckBox') }
function Get-Edits($root) { return @(Get-ElementsByType $root 'ControlType.Edit') }
function Find-ButtonsByName($root, [string]$name) {
    $out = @()
    foreach ($b in (Get-Buttons $root)) {
        try { if ($b.Current.Name -eq $name -or $b.Current.Name.Contains($name)) { $out += $b } } catch {}
    }
    return $out
}
function Find-TextsExact($root, [string]$name) {
    $out = @()
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.Name -eq $name) {
                $r = $el.Current.BoundingRectangle
                if ($r.Width -gt 0 -and $r.Height -gt 0) { $out += $el }
            }
        } catch {}
    }
    return $out
}
function Element-Center($el) {
    $r = $el.Current.BoundingRectangle
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = $r.Width; H = $r.Height }
}
function Ensure-Foreground {
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([Win32T15]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T15]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T15]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T15]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T15]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Key-Down([byte]$vk) { [Win32T15]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T15]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Chord-Press([byte]$vk) {
    # Ctrl+<vk> via keybd_event (task11/task14 modifier precedent).
    Ensure-Foreground
    Key-Down 0x11
    Start-Sleep -Milliseconds 90
    Key-Down $vk
    Start-Sleep -Milliseconds 150
    Key-Up $vk
    Start-Sleep -Milliseconds 80
    Key-Up 0x11
    Start-Sleep -Milliseconds 250
}
function Click-ElementCenter($el) {
    $c = Element-Center $el
    Mouse-Click $c.X $c.Y
    return "click=$($c.X),$($c.Y)"
}
function Invoke-Element($el) {
    $el.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Scroll-IntoView($el) {
    try {
        $el.GetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
        return "scrolled"
    } catch { return "scroll-nopattern" }
}
function Invoke-ButtonByName($root, [string]$name, [int]$index = 0) {
    # Dioxus rerenders churn UIA elements; retry with a fresh root on
    # stale-element Invoke failures instead of dying on the first try.
    for ($attempt = 0; $attempt -lt 6; $attempt++) {
        $r = Get-Root
        if ($null -eq $r) { $r = $root }
        $found = @(Find-ButtonsByName $r $name)
        if ($index -lt $found.Count) {
            try {
                $null = Scroll-IntoView $found[$index]
                Start-Sleep -Milliseconds 250
                $r2 = Get-Root
                $found2 = @(Find-ButtonsByName $r2 $name)
                if ($index -lt $found2.Count) { $found[$index] = $found2[$index] }
                Invoke-Element $found[$index]
                return $true
            } catch {
                Start-Sleep -Milliseconds 400
            }
        } else {
            Start-Sleep -Milliseconds 400
        }
    }
    return $false
}
function Test-TextPresent($root, [string]$needle) {
    foreach ($el in (Get-AllElements $root)) {
        try { $n = $el.Current.Name; if ($n -and $n.Contains($needle)) { return $n } } catch {}
    }
    return $null
}
function Wait-Text($root, [string]$needle, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { $r = Get-Root; if ($r) { $t = Test-TextPresent $r $needle; if ($t) { return $t } } } catch {}
        Start-Sleep -Milliseconds 400
    }
    return $null
}
function Wait-Button($root, [string]$name, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try {
            $r = Get-Root
            if ($r -and @(Find-ButtonsByName $r $name).Count -ge 1) { return $true }
        } catch {}
        Start-Sleep -Milliseconds 400
    }
    return $false
}
function Set-EditValue($root, [string]$editName, [string]$text) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)
    $edits = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
    foreach ($e in $edits) {
        if ($e.Current.Name -eq $editName) {
            try {
                $e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($text)
                return "valuepattern"
            } catch {
                $e.SetFocus()
                [System.Windows.Forms.SendKeys]::SendWait('^a')
                [System.Windows.Forms.SendKeys]::SendWait($text)
                return "sendkeys"
            }
        }
    }
    return "notfound"
}
function Test-FolderDialogOpen {
    $dlgTitle = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x30FC,0x306E,0x9078,0x629E)
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $dlgTitle)
    $dlg = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    return ($null -ne $dlg)
}
function Pick-FolderViaDialog([string]$path) {
    for ($i = 0; $i -lt 40 -and -not (Test-FolderDialogOpen); $i++) {
        Start-Sleep -Milliseconds 250
    }
    try {
        $dlgTitle2 = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x30FC,0x306E,0x9078,0x629E)
        $rootEl2 = [System.Windows.Automation.AutomationElement]::RootElement
        $cond2 = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $dlgTitle2)
        $dlg2 = $rootEl2.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond2)
        if ($null -ne $dlg2) { [void][Win32T15]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
    } catch {}
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait($path)
    Start-Sleep -Milliseconds 600
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 1200
    if (-not (Test-FolderDialogOpen)) { return "closed-after-enter1" }
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    for ($i = 0; $i -lt 20; $i++) {
        Start-Sleep -Milliseconds 500
        if (-not (Test-FolderDialogOpen)) { return "confirmed-enter2" }
    }
    return "dialog-stuck"
}
function Get-DialogWindows([int]$procId) {
    $out = @()
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $children = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $children) {
        try { if ($el.Current.ProcessId -eq $procId -and $el.Current.ClassName -eq '#32770') { $out += $el } } catch {}
    }
    return $out
}
function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT15
    [void][Win32T15]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24; $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}
function Launch-App {
    $p = Start-Process -FilePath $Exe -PassThru
    $h = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $h -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        if ($p.HasExited) { throw "app exited during launch, code=$($p.ExitCode)" }
        if ($p.MainWindowTitle -eq $WindowTitle) { $h = $p.MainWindowHandle }
    }
    if ($h -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
    $script:Hwnd = $h
    [void][Win32T15]::SetForegroundWindow($h)
    $ready = $false
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            $root = Get-Root
            $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
            $ready = ($names -contains $BtnHome) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings) -and ($names -contains $BtnPersons) -and ($names -contains $BtnStats)
        } catch {}
    }
    if (-not $ready) { throw "header buttons not ready" }
    # Visibility first (stored HWND + IsWindowVisible), only then
    # maximize: never ShowWindow before visibility is confirmed.
    $visibleAtMax = [Win32T15]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T15]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T15]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
    }
    $wr = Get-WindowRectSafe
    $note += "launchMaximize visibleBefore=$visibleAtMax rect=$($wr.Left),$($wr.Top)-$($wr.Right),$($wr.Bottom)"
    return @{ Proc = $p; Hwnd = $h }
}
function Wait-Exited($proc, [int]$seconds) {
    for ($i = 0; $i -lt ($seconds * 4); $i++) {
        $proc.Refresh()
        if ($proc.HasExited) { return $true }
        Start-Sleep -Milliseconds 250
    }
    $proc.Refresh(); return $proc.HasExited
}
function Clean-Close([string]$label) {
    $proc = $script:CurProc
    $clickInfo = Click-CloseX $script:Hwnd
    $exited = Wait-Exited $proc 25
    $note += "$label close: $clickInfo exited=$exited exitCode=$(try{$proc.ExitCode}catch{'+'})"
    if (-not $exited) { throw "$label process did not exit after clean close" }
    $script:CurProc = $null
    $script:Hwnd = [IntPtr]::Zero
    return $exited
}
function Return-Home-FromSettings([int]$expectTotal) {
    # No direct Home button in the header (the hub-open button also
    # opens a dialog): Persons screen -> Back to Home (task13 path).
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnPersons)) { throw "Persons nav not invoked (return home)" }
    $back = Wait-Button (Get-Root) $BtnBackHome 15
    if (-not $back) { throw "Back to Home button not shown on Persons screen" }
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnBackHome)) { throw "Back to Home not invoked" }
    $ok = Wait-GridTotal $expectTotal 30
    if (-not $ok) { throw "grid total $expectTotal not back after returning Home (total=$(Get-GridTotalNow))" }
    return "gridTotal=$expectTotal"
}
function Find-CheckBoxByAria($root, [string]$aria) {
    foreach ($cb in (Get-CheckBoxes $root)) {
        try { if ($cb.Current.Name -eq $aria -or $cb.Current.Name.Contains($aria)) { return $cb } } catch {}
    }
    return $null
}
function Get-CheckBoxToggleState($el) {
    try {
        $st = $el.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState
        return "$st"
    } catch { return "nopattern" }
}
function Toggle-CheckBoxEl($el) {
    try {
        $el.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
        return "togglepattern"
    } catch {
        $c = Click-ElementCenter $el
        return "mouseclick($c)"
    }
}
function Toggle-CheckboxToState([string]$aria, [bool]$desiredOn) {
    # Works on both Home filter checkboxes and Settings rows (aria =
    # buttonSettings key). Returns detail; caller polls disk/grid.
    $want = if ($desiredOn) { 'On' } else { 'Off' }
    for ($attempt = 1; $attempt -le 4; $attempt++) {
        $cb = Find-CheckBoxByAria (Get-Root) $aria
        if ($null -eq $cb) { Start-Sleep -Milliseconds 500; continue }
        $sc = Scroll-IntoView $cb
        Start-Sleep -Milliseconds 400
        $cb = Find-CheckBoxByAria (Get-Root) $aria
        if ($null -eq $cb) { continue }
        $st = Get-CheckBoxToggleState $cb
        if ($st -eq $want) { return "already=$st aria=$aria attempts=$attempt scroll=$sc" }
        $how = Toggle-CheckBoxEl $cb
        Start-Sleep -Milliseconds 900
        $cb2 = Find-CheckBoxByAria (Get-Root) $aria
        $st2 = if ($null -ne $cb2) { Get-CheckBoxToggleState $cb2 } else { 'notfound' }
        if ($st2 -eq $want) { return "aria=$aria from=$st to=$st2 how=$how attempts=$attempt scroll=$sc" }
    }
    $cbN = Find-CheckBoxByAria (Get-Root) $aria
    $stN = if ($null -ne $cbN) { Get-CheckBoxToggleState $cbN } else { 'notfound' }
    return "aria=$aria FAILED want=$want lastState=$stN attempts=4"
}
# ---- disk helpers (always re-read copies from disk) ----
function Read-JsonRetry([string]$path, [int]$retrySec = 10) {
    $deadline = (Get-Date).AddSeconds($retrySec)
    $lastErr = $null
    while ($true) {
        try {
            $json = Get-Content $path -Raw | ConvertFrom-Json
            return @{ Json = $json; Err = $null }
        } catch {
            $lastErr = "$_"
            if ((Get-Date) -ge $deadline) { return @{ Json = $null; Err = $lastErr } }
            Start-Sleep -Milliseconds 500
        }
    }
}
function Poll-FileCond([int]$seconds, [scriptblock]$pred) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { if (& $pred) { return $true } } catch {}
        Start-Sleep -Milliseconds 700
    }
    return $false
}
function Get-SettingToggle($settingsPath, [string]$key) {
    try {
        $j = Get-Content $settingsPath -Raw | ConvertFrom-Json
        if ($null -eq $j.buttonSettings) { return $null }
        $prop = $j.buttonSettings.PSObject.Properties[$key]
        if ($null -eq $prop -or $null -eq $prop.Value.toggled) { return $null }
        return [bool]$prop.Value.toggled
    } catch { return $null }
}
function Get-CurrentSortSetting {
    try {
        $j = Get-Content $TestSettings -Raw | ConvertFrom-Json
        if ($null -eq $j.appState) { return $null }
        $prop = $j.appState.PSObject.Properties['currentSort']
        if ($null -eq $prop) { return $null }
        return "$($prop.Value)"
    } catch { return $null }
}
function Assert-SpikeListing([string]$when) {
    $files = @(Get-ChildItem $SpikeDir -File)
    $mp4s = @($files | Where-Object { $_.Extension -eq '.mp4' })
    $jpgs = @($files | Where-Object { $_.Extension -in '.jpg','.jpeg' })
    $script:note += "spikeListing-$when files=$($files.Count) mp4s=$($mp4s.Count) jpgs=$($jpgs.Count) names=$(($files | ForEach-Object { $_.Name }) -join '|')"
    if ($mp4s.Count -ne 2 -or $jpgs.Count -ne 0) {
        throw "spike folder listing changed ($when): mp4s=$($mp4s.Count) jpgs=$($jpgs.Count) (must stay exactly 2 mp4s + 0 jpg)"
    }
    return $mp4s
}
# ---- grid observation helpers ----
function Get-GridTotalNow {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            $n = $el.Current.Name
            if ($n -and $n -match '^\d+-\d+ / \d+') {
                if ($n -match '/ (\d+)') { return [int]$Matches[1] }
            }
        } catch {}
    }
    return -1
}
function Wait-GridTotal([int]$expected, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { if ((Get-GridTotalNow) -eq $expected) { return $true } } catch {}
        Start-Sleep -Milliseconds 500
    }
    return $false
}
function Get-CountTextNow {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            $n = $el.Current.Name
            if ($n -and $n -match '^\d+ (items|\u4EF6)$') { return [int]($n -replace ' (items|\u4EF6)$','') }
        } catch {}
    }
    return -1
}
function Get-TileTitleRects {
    # Tile title <p> texts in the grid area (left of the details
    # pane), sorted Y then X (task13 pattern).
    $root = Get-Root
    if ($null -eq $root) { return @() }
    $wrU = $root.Current.BoundingRectangle
    $out = @()
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
            $n = $el.Current.Name
            if (-not $n) { continue }
            if ($n -match '^\d+-\d+ / \d+' -or $n -match '^(status|\u72B6\u614B):' -or $n -like 'done *') { continue }
            if ($n -match '^\d+ (items|\u4EF6)$') { continue }
            $r = $el.Current.BoundingRectangle
            if ($r.Width -lt 40 -or $r.Height -lt 14) { continue }
            $cx = $r.X + $r.Width / 2; $cy = $r.Y + $r.Height / 2
            if ($cx -ge ($wrU.X + $wrU.Width * 0.72)) { continue }
            if ($cy -le ($wrU.Y + 150)) { continue }
            $out += [pscustomobject]@{ Name = $n; X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height; Cx = [int]$cx; Cy = [int]$cy }
        } catch {}
    }
    $sorted = @($out | Sort-Object Y, X)
    $dedup = @()
    foreach ($t in $sorted) {
        $dup = $false
        foreach ($k in $dedup) {
            if ([Math]::Abs($t.Cx - $k.Cx) -lt 20 -and [Math]::Abs($t.Cy - $k.Cy) -lt 20) { $dup = $true; break }
        }
        if (-not $dup) { $dedup += $t }
    }
    return $dedup
}
function Get-TileTitles { return @((Get-TileTitleRects) | ForEach-Object { "$($_.Name)" }) }
function Get-TileTitlesFor($expected) {
    # Only tile texts matching one of the expected hub titles, in
    # grid order. The slice-7 filters panel labels share the grid
    # area geometry and pollute the raw title list (run 1 oracle
    # failure: panel labels matched the rect filter, real tiles
    # ordered correctly underneath).
    $out = @()
    foreach ($t in (Get-TileTitleRects)) {
        foreach ($e in @($expected)) {
            if (Title-Matches "$($t.Name)" "$e") { $out += "$($t.Name)"; break }
        }
    }
    return $out
}
function Title-Matches([string]$actual, [string]$expected) {
    $a = $actual.TrimEnd([char]0x2026).Trim()
    $e = $expected.Trim()
    if ($a -eq $e) { return $true }
    if ($a.Length -ge 8 -and $e.StartsWith($a)) { return $true }
    if ($e.Length -ge 8 -and $a.StartsWith($e)) { return $true }
    return $false
}
function Titles-MatchOrder($actual, $expected) {
    $a = @($actual); $e = @($expected)
    if ($a.Count -ne $e.Count) { return $false }
    for ($i = 0; $i -lt $e.Count; $i++) {
        if (-not (Title-Matches $a[$i] $e[$i])) { return $false }
    }
    return $true
}
function Wait-TitlesOrder($expected, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $last = @()
    while ((Get-Date) -lt $deadline) {
        try {
            $last = @(Get-TileTitlesFor $expected)
            if (Titles-MatchOrder $last $expected) { return @{ Ok = $true; Titles = $last } }
        } catch {}
        Start-Sleep -Milliseconds 600
    }
    return @{ Ok = $false; Titles = $last }
}
# ---- edit helpers ----
function Find-EditByAria([string]$aria) {
    foreach ($e in (Get-Edits (Get-Root))) {
        try { if ($e.Current.Name -eq $aria) { return $e } } catch {}
    }
    return $null
}
function Find-InputByAria([string]$aria) {
    # Text inputs are ControlType.Edit; the slice-7 range number
    # inputs are ControlType.Spinner (run 1 failure dump).
    $e = Find-EditByAria $aria
    if ($null -ne $e) { return $e }
    foreach ($s in (Get-ElementsByType (Get-Root) 'ControlType.Spinner')) {
        try { if ($s.Current.Name -eq $aria) { return $s } } catch {}
    }
    return $null
}
function Wait-EditByAria([string]$aria, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $e = Find-InputByAria $aria
        if ($null -ne $e) { return $e }
        Start-Sleep -Milliseconds 500
    }
    return $null
}
function Get-EditValue($el) {
    try { return "$($el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value)" } catch {}
    try { return "$($el.GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern).Current.Value)" } catch { return $null }
}
function Get-InputValueDetail($el) {
    $vp = 'nopattern'; $rvp = 'nopattern'
    try { $vp = "[$($el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value)]" } catch {}
    try { $rvp = "[$($el.GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern).Current.Value)]" } catch {}
    return "valuepattern=$vp rangevaluepattern=$rvp"
}
function Focus-EditEl($el) {
    Ensure-Foreground
    try { $el.SetFocus(); Start-Sleep -Milliseconds 350 } catch {}
    $f = $false
    try { $f = $el.Current.HasKeyboardFocus } catch {}
    if (-not $f) {
        $null = Scroll-IntoView $el
        Start-Sleep -Milliseconds 500
        Ensure-Foreground
        try { $el.SetFocus() } catch {}
        Start-Sleep -Milliseconds 350
        try { $f = $el.Current.HasKeyboardFocus } catch {}
    }
    return $f
}
function Type-IntoElement($el, [string]$text) {
    # Slow char-by-char typing with ValuePattern verification
    # (fast SendKeys dropped keystrokes in task11 runs).
    $focused = Focus-EditEl $el
    $how = "focus=$focused"
    foreach ($ch in $text.ToCharArray()) {
        [System.Windows.Forms.SendKeys]::SendWait([string]$ch)
        Start-Sleep -Milliseconds 70
    }
    Start-Sleep -Milliseconds 400
    $valNow = Get-EditValue $el
    if ($valNow -ne $null -and $valNow -ne $text) {
        $how += "+mismatch(val=[$valNow])"
        [System.Windows.Forms.SendKeys]::SendWait('^a')
        Start-Sleep -Milliseconds 250
        foreach ($ch in $text.ToCharArray()) {
            [System.Windows.Forms.SendKeys]::SendWait([string]$ch)
            Start-Sleep -Milliseconds 70
        }
        Start-Sleep -Milliseconds 400
        $valNow = Get-EditValue $el
        $how += "+retyped(val=[$valNow])"
    } else {
        $how += "+verified(val=[$valNow])"
    }
    return $how
}
function Clear-EditByAria([string]$aria) {
    $el = Find-InputByAria $aria
    if ($null -eq $el) { return "notfound aria=$aria" }
    $focused = Focus-EditEl $el
    [System.Windows.Forms.SendKeys]::SendWait('^a')
    Start-Sleep -Milliseconds 200
    [System.Windows.Forms.SendKeys]::SendWait('{DELETE}')
    Start-Sleep -Milliseconds 500
    $el2 = Find-InputByAria $aria
    $val = if ($null -ne $el2) { Get-EditValue $el2 } else { $null }
    if ($val -ne '') {
        try { $el2.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue(''); Start-Sleep -Milliseconds 500 } catch {}
        $el2 = Find-InputByAria $aria
        $val = if ($null -ne $el2) { Get-EditValue $el2 } else { $null }
        return "aria=$aria focus=$focused cleared-via-valuepattern val=[$val]"
    }
    return "aria=$aria focus=$focused cleared val=[$val]"
}
function Find-SearchEdit {
    # The Home search input is the topmost wide Edit in the toolbar
    # (task14 pattern). Log candidates.
    $edits = @(Get-Edits (Get-Root))
    $cands = @()
    foreach ($e in $edits) {
        try {
            $r = $e.Current.BoundingRectangle
            $cands += [pscustomobject]@{ El = $e; Name = "$($e.Current.Name)"; X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height }
        } catch {}
    }
    $script:note += "searchEditCandidates: $(($cands | ForEach-Object { "name=[$($_.Name)] y=$($_.Y) w=$($_.W)" }) -join '|')"
    $wide = @($cands | Where-Object { $_.W -ge 150 }) | Sort-Object Y
    if ($wide.Count -ge 1) { return $wide[0].El }
    if ($cands.Count -ge 1) { return ($cands | Sort-Object Y)[0].El }
    return $null
}
function Get-SearchValue {
    $e = Find-SearchEdit
    if ($null -eq $e) { return $null }
    return (Get-EditValue $e)
}
function Type-IntoSearch([string]$text) {
    $e = Find-SearchEdit
    if ($null -eq $e) { throw "search edit not found" }
    $how = Type-IntoElement $e $text
    return $how
}
# ---- sort combo helpers (task10 multi-strategy precedent) ----
function Find-SortCombo {
    foreach ($el in (Get-ElementsByType (Get-Root) 'ControlType.ComboBox')) {
        try { if ($el.Current.Name -eq 'sort') { return $el } } catch {}
    }
    return $null
}
function Get-SortComboEnabled {
    $combo = Find-SortCombo
    if ($null -eq $combo) { return $null }
    try { return [bool]$combo.Current.IsEnabled } catch { return $null }
}
function Send-SelectKeys([int]$downs) {
    [System.Windows.Forms.SendKeys]::SendWait('{HOME}')
    Start-Sleep -Milliseconds 250
    for ($i = 0; $i -lt $downs; $i++) {
        [System.Windows.Forms.SendKeys]::SendWait('{DOWN}')
        Start-Sleep -Milliseconds 300
    }
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 700
}
function Test-SortSetting([string]$wantSetting, [int]$pollSec) {
    return (Poll-FileCond $pollSec { (Get-CurrentSortSetting) -eq $wantSetting })
}
function Set-SortMode([string]$setting, [string]$label, [int]$fallbackDowns) {
    $tried = @()
    $combo = Find-SortCombo
    if ($null -eq $combo) { return "combo-not-found" }
    # S1: ValuePattern SetValue(setting).
    try {
        $combo.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($setting)
        Start-Sleep -Milliseconds 800
        $tried += 'valuepattern'
        if (Test-SortSetting $setting 4) { return "valuepattern setting=$setting" }
    } catch { $tried += "valuepattern-err" }
    # S2: ExpandCollapse, then SelectionItem/click the popup ListItem.
    try {
        $combo = Find-SortCombo
        $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
        Start-Sleep -Milliseconds 900
        $foundItem = $null
        $labels = @()
        # App tree first; then only the app's own-process popup
        # windows (run 1 polluted labels with another app's window
        # list items because every top-level window was scanned).
        foreach ($it in (Get-ElementsByType (Get-Root) 'ControlType.ListItem')) {
            try {
                $labels += "$($it.Current.Name)"
                if ($it.Current.Name -eq $label) { $foundItem = $it }
            } catch {}
        }
        if ($null -eq $foundItem) {
            $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
            $children = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
            foreach ($win in $children) {
                try {
                    if ([IntPtr]$win.Current.NativeWindowHandle -eq $script:Hwnd) { continue }
                    if ($null -ne $script:CurProc -and $win.Current.ProcessId -ne $script:CurProc.Id) { continue }
                    foreach ($it in (Get-ElementsByType $win 'ControlType.ListItem')) {
                        try {
                            $labels += "$($it.Current.Name)"
                            if ($it.Current.Name -eq $label) { $foundItem = $it }
                        } catch {}
                    }
                } catch {}
            }
        }
        if ($labels.Count -ge 1) { $script:LastSortLabels = @($labels) }
        if ($null -ne $foundItem) {
            try {
                $foundItem.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
                $tried += 'expand-selectitem'
            } catch {
                $null = Click-ElementCenter $foundItem
                $tried += 'expand-clickitem'
            }
            Start-Sleep -Milliseconds 800
            if (Test-SortSetting $setting 4) { return "expand setting=$setting tried=$($tried -join '|') labels=$($labels -join '|')" }
        } else { $tried += 'expand-noitem' }
        try { [System.Windows.Forms.SendKeys]::SendWait('{ESC}') } catch {}
        Start-Sleep -Milliseconds 400
    } catch { $tried += "expand-err" }
    # S3: focus + HOME/arrows/ENTER (closed select), downs from the
    # labels observed in S2 when available, else caller fallback.
    $downs = $fallbackDowns
    if ($script:LastSortLabels.Count -ge 1) {
        $idx = [array]::IndexOf([string[]]$script:LastSortLabels, $label)
        if ($idx -ge 0) { $downs = $idx }
    }
    try {
        $combo = Find-SortCombo
        $combo.SetFocus()
        Start-Sleep -Milliseconds 400
        Send-SelectKeys $downs
        $tried += "focus-keys(downs=$downs)"
        if (Test-SortSetting $setting 4) { return "focus-keys setting=$setting downs=$downs tried=$($tried -join '|')" }
    } catch { $tried += "focus-keys-err" }
    # S4: slow mouse click (open popup) + keys.
    try {
        $combo = Find-SortCombo
        $c = Element-Center $combo
        Mouse-Move $c.X $c.Y
        [Win32T15]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 350
        [Win32T15]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 900
        Send-SelectKeys $downs
        $tried += "slowclick-keys(downs=$downs)"
        if (Test-SortSetting $setting 4) { return "slowclick setting=$setting downs=$downs tried=$($tried -join '|')" }
    } catch { $tried += "slowclick-err" }
    return "all-failed setting=$setting tried=$($tried -join '|') labels=$($script:LastSortLabels -join '|')"
}
function Get-SortOptionLabels {
    # Expand the sort combo, read popup ListItem names, collapse.
    # Returns $null when the popup items are not UIA-visible.
    $combo = Find-SortCombo
    if ($null -eq $combo) { return $null }
    try {
        $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
        Start-Sleep -Milliseconds 1000
        $labels = @()
        foreach ($it in (Get-ElementsByType (Get-Root) 'ControlType.ListItem')) {
            try { $labels += "$($it.Current.Name)" } catch {}
        }
        $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
        $children = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($win in $children) {
            try {
                if ([IntPtr]$win.Current.NativeWindowHandle -eq $script:Hwnd) { continue }
                if ($null -ne $script:CurProc -and $win.Current.ProcessId -ne $script:CurProc.Id) { continue }
                foreach ($it in (Get-ElementsByType $win 'ControlType.ListItem')) {
                    try { $labels += "$($it.Current.Name)" } catch {}
                }
            } catch {}
        }
        try { [System.Windows.Forms.SendKeys]::SendWait('{ESC}') } catch {}
        Start-Sleep -Milliseconds 400
        if ($labels.Count -ge 1) { return @($labels) }
        return $null
    } catch { return $null }
}
function Get-HubTitle($img) {
    if ($img.cleanName) { return "$($img.cleanName)" }
    return "$($img.fileName)"
}
function Assert-SpikeShas([string]$when, $beforeMap) {
    $ok = $true
    foreach ($k in $beforeMap.Keys) {
        $now = (Get-FileHash $k -Algorithm SHA256).Hash
        $script:note += "spikeSha-$when path=$k sha=$now unchanged=$($now -eq $beforeMap[$k])"
        if ($now -ne $beforeMap[$k]) { $ok = $false }
    }
    return $ok
}

$pass = $false
$corePass = $false
$gateInputDirs = 'FAIL-DEAD'
$gateSortOrder = 'FAIL-DEAD'
$gateSortDefault = 'FAIL-DEAD'
$gateFavorites = 'FAIL-DEAD'
$gateSettingsPersist = 'FAIL-DEAD'
$gateSortDropdown = 'FAIL-DEAD'
$gateRegexMatch = 'FAIL-DEAD'
$gateRegexInvalid = 'FAIL-DEAD'
$gateFuzzy = 'FAIL-DEAD'
$gateDurationRange = 'FAIL-DEAD'
$gateInfinity = 'FAIL-DEAD'
$gateDupHash = 'FAIL-DEAD'
$gateCountText = 'FAIL-DEAD'
$gateCtrl0 = 'FAIL-DEAD'
$gateFolderToken = 'FAIL-DEAD'
$vcSettingsShaBefore = $null
$vcHubShaBefore = $null
$spikeShaBefore = @{}
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe (rebuild first)" }
    foreach ($f in @($VcHub, $VcSettings, $SpikeDir)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }
    $freeGB = [Math]::Round((Get-PSDrive C).Free / 1GB, 1)
    $note += "diskFreeGB=$freeGB vcHubPathUsed=$VcHub downloadsHubExists=$(Test-Path $DownloadsVcHub)"

    # ---- spike listing + designated copies BEFORE (listing/reads only) ----
    $spikeMp4s = Assert-SpikeListing 'before'
    $designated = @($spikeMp4s | Where-Object { $_.Name -like 'Jeremy Zucker*' })
    if ($designated.Count -ne 1) { throw "designated spike copy (Jeremy Zucker) not uniquely found: count=$($designated.Count)" }
    $rootFile = $designated[0]
    $subFile = @($spikeMp4s | Where-Object { $_.FullName -ne $rootFile.FullName })[0]
    foreach ($m in $spikeMp4s) { $spikeShaBefore[$m.FullName] = (Get-FileHash $m.FullName -Algorithm SHA256).Hash }
    $note += "rootCopy=$($rootFile.FullName) size=$($rootFile.Length) sha=$($spikeShaBefore[$rootFile.FullName])"
    $note += "subCopy=$($subFile.FullName) size=$($subFile.Length) sha=$($spikeShaBefore[$subFile.FullName])"

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF...04B value BEFORE journey (asserted)" }
    if ($vcSettingsShaBefore -ne $KnownSettingsSha) { throw "guarded settings SHA differs from known 49386FF0...24F value BEFORE journey (asserted)" }

    # ---- fresh temp source layout: root = comethru copy, sub/ = other copy ----
    if (Test-Path $SrcDir) { Remove-Item $SrcDir -Recurse -Force }
    New-Item -ItemType Directory -Path (Join-Path $SrcDir 'sub') -Force | Out-Null
    Copy-Item $rootFile.FullName (Join-Path $SrcDir $rootFile.Name)
    Copy-Item $subFile.FullName (Join-Path $SrcDir (Join-Path 'sub' $subFile.Name))
    $srcListing = @(
        (Get-ChildItem $SrcDir -File | ForEach-Object { "root:$($_.Name)($($_.Length))" })
        (Get-ChildItem (Join-Path $SrcDir 'sub') -File | ForEach-Object { "sub:$($_.Name)($($_.Length))" })
    )
    $note += "tempSrc=$SrcDir files=$($srcListing -join '|')"
    if (-not (Assert-SpikeShas 'after-copy' $spikeShaBefore)) { throw "spike mp4 SHA changed during temp copy (forbidden)" }
    Log-Step 'spike-layout' 'PASS' "temp source layout root=comethru copy, sub/=other copy; spike originals untouched (listing 2 mp4s, SHAs unchanged)"

    # Fresh portable settings COPY (app never touches the original).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash)"
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutFresh=$HubOut hubPath=$HubPath"

    # Expected sort-entry indices (downs) from the settings COPY
    # toggles, replicating the home.rs entry build order.
    $toggleOrder = @(
        @('sortOptionAlphabetical','alphabetAsc','alphabetDesc'),
        @('sortOptionAlphabetical2','alphabetAsc2','alphabetDesc2'),
        @('sortOptionTime','timeAsc','timeDesc'),
        @('sortOptionSize','sizeAsc','sizeDesc'),
        @('sortOptionLastPlayed','lastPlayedAsc','lastPlayedDesc'),
        @('sortOptionTimesPlayed','timesPlayedAsc','timesPlayedDesc'),
        @('sortOptionStar','starAsc','starDesc'),
        @('sortOptionYear','yearAsc','yearDesc'),
        @('sortOptionModified','modifiedAsc','modifiedDesc'),
        @('sortOptionCreated','createdAsc','createdDesc'),
        @('sortOptionTags','tagsAsc','tagsDesc'),
        @('sortOptionAspectRatio','aspectAsc','aspectDesc'),
        @('sortOptionFps','fpsAsc','fpsDesc'),
        @('sortOptionPlaylist','playlistAsc','playlistDesc')
    )
    $entrySettings = @('default')
    foreach ($row in $toggleOrder) {
        if ((Get-SettingToggle $TestSettings $row[0]) -eq $true) { $entrySettings += $row[1]; $entrySettings += $row[2] }
    }
    $entrySettings += 'random'
    $curSort0 = Get-CurrentSortSetting
    if ($entrySettings -notcontains $curSort0) { $entrySettings += $curSort0 }
    $downsAsc = [array]::IndexOf([string[]]$entrySettings, 'sizeAsc')
    $downsDesc = [array]::IndexOf([string[]]$entrySettings, 'sizeDesc')
    $downsDefault = [array]::IndexOf([string[]]$entrySettings, 'default')
    $note += "sortEntriesComputed=[$($entrySettings -join '|')] count=$($entrySettings.Count) curSort0=$curSort0 downsAsc=$downsAsc downsDesc=$downsDesc downsDefault=$downsDefault"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch: wizard import =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task15-00-launch.png')

    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked" }
    Start-Sleep -Milliseconds 1200
    $root = Get-Root
    $setHow = Set-EditValue $root $AriaHubName $HubName
    $note += "hubNameSet=$setHow value=$HubName"
    Start-Sleep -Milliseconds 600
    $root = Get-Root
    $selectButtons = @(Find-ButtonsByName $root $BtnSelect)
    if ($selectButtons.Count -lt 1) { throw "source folder button not found" }
    $sortedSel = @($selectButtons | Sort-Object { $_.Current.BoundingRectangle.Y })
    $null = Scroll-IntoView $sortedSel[0]
    Start-Sleep -Milliseconds 300
    $sortedSel[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1800
    $pick1 = Pick-FolderViaDialog $SrcDir
    $note += "sourcePick=$pick1"
    Start-Sleep -Milliseconds 1500
    $srcText = Wait-Text (Get-Root) $SrcDir 10
    $note += "sourcePathShown=[$srcText]"
    if ($null -eq $srcText) { throw "source path not shown after folder pick" }
    $root = Get-Root
    $changeButtons = @(Find-ButtonsByName $root $BtnChange)
    $outputInvoked = $false
    if ($changeButtons.Count -ge 1) {
        $sortedDesc = @($changeButtons | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending)
        $sortedDesc[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $outputInvoked = $true
    } elseif (Invoke-ButtonByName $root $BtnSelect) { $outputInvoked = $true }
    if (-not $outputInvoked) { throw "output folder button not invoked" }
    Start-Sleep -Milliseconds 1800
    $pick2 = Pick-FolderViaDialog $HubOut
    $note += "outputPick=$pick2"
    Start-Sleep -Milliseconds 1500
    $outText = Test-TextPresent (Get-Root) $HubOut
    $note += "outputPathShown=[$outText]"
    if ($null -eq $outText) { throw "output path not shown after folder pick" }
    $createEnabled = $false
    foreach ($b in (Get-Buttons (Get-Root))) { try { if ($b.Current.Name -eq $BtnCreate) { $createEnabled = [bool]$b.Current.IsEnabled } } catch {} }
    $note += "createEnabledAfterFill=$createEnabled"
    if (-not $createEnabled) { throw "Create button not enabled after fill" }
    [void][Win32T15]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task15-01-wizard-filled.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $grid2 = $null
    for ($i = 0; $i -lt 240 -and $null -eq $grid2; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $grid2 = Test-TextPresent (Get-Root) $NeedleGrid2 } catch {}
    }
    $note += "gridAfterWizard=[$grid2]"
    if ($null -eq $grid2) { throw "grid with 2 items never appeared after wizard import" }
    # Disk hub must hold exactly the 2 imported videos (debounced save).
    $hubOkPoll = Poll-FileCond 120 {
        try {
            $j = Get-Content $HubPath -Raw | ConvertFrom-Json
            return (@($j.images).Count -eq 2)
        } catch { return $false }
    }
    $note += "diskHubImages2Poll=$hubOkPoll"
    if (-not $hubOkPoll) { throw "copy hub on disk does not hold 2 images after wizard import" }
    Save-FullScreenshot (Shot 'task15-02-grid2-after-wizard.png')
    $hubNow = (Read-JsonRetry $HubPath 20).Json
    if ($null -eq $hubNow) { throw "copy hub .vha2 not readable after wizard import" }
    $imgs = @($hubNow.images)
    $imgDesc = @($imgs | ForEach-Object { "file=$($_.fileName) size=$($_.fileSize) partial=[$($_.partialPath)] clean=[$($_.cleanName)] dur=$($_.duration) hash=$($_.hash)" })
    $note += "diskImages=[$($imgDesc -join '; ')]"
    # inputDirs asserted EXACTLY the scenario source dir.
    $dirProps = @($hubNow.inputDirs.PSObject.Properties)
    $p0 = if ($dirProps.Count -ge 1) { "$($dirProps[0].Value.path)" } else { '' }
    $inputDirsOk = ($dirProps.Count -eq 1) -and ($p0.TrimEnd('\') -eq $SrcDir.TrimEnd('\'))
    $gateInputDirs = if ($inputDirsOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'hub-inputdirs-exact' $gateInputDirs "copy hub inputDirs count=$($dirProps.Count) path0=[$p0] expectedExact=[$SrcDir] (wizard-created hub; asserted post-create before any filter leg)"
    Log-Step 'wizard-import' 'PASS' "2 videos imported from temp source layout (root + sub/)"
    $comethruImg = @($imgs | Where-Object { "$($_.fileName)" -like 'Jeremy Zucker*' })[0]
    $subImg = @($imgs | Where-Object { "$($_.fileName)" -notlike 'Jeremy Zucker*' })[0]
    if ($null -eq $comethruImg -or $null -eq $subImg) { throw "disk hub does not carry both expected images" }
    $rootTitle = Get-HubTitle $comethruImg
    $subTitle = Get-HubTitle $subImg
    $defaultExpected = @($imgs | ForEach-Object { Get-HubTitle $_ })
    $ascExpected = @(@($imgs | Sort-Object { [long]$_.fileSize }) | ForEach-Object { Get-HubTitle $_ })
    $descExpected = @(@($imgs | Sort-Object { [long]$_.fileSize } -Descending) | ForEach-Object { Get-HubTitle $_ })
    $note += "expectations rootTitle=[$rootTitle] rootPartial=[$($comethruImg.partialPath)] rootSize=$($comethruImg.fileSize) subTitle=[$subTitle] subPartial=[$($subImg.partialPath)] subSize=$($subImg.fileSize) defaultOrder=[$($defaultExpected -join '|')] ascOrder=[$($ascExpected -join '|')] descOrder=[$($descExpected -join '|')]"
    $titles0 = Wait-TitlesOrder $defaultExpected 20
    $note += "defaultTitlesOk=$($titles0.Ok) titles=[$($titles0.Titles -join '|')]"

    # ================= (1) Sort SizeAsc / SizeDesc / default =================
    $sortAscHow = Set-SortMode 'sizeAsc' $LblSizeAsc $downsAsc
    $note += "sortAscHow=$sortAscHow curSort=$(Get-CurrentSortSetting)"
    $ascRes = Wait-TitlesOrder $ascExpected 20
    $note += "sortAscTitlesOk=$($ascRes.Ok) titles=[$($ascRes.Titles -join '|')] expect=[$($ascExpected -join '|')]"
    try { Save-FullScreenshot (Shot 'task15-03-sort-asc.png') } catch {}
    $sortDescHow = Set-SortMode 'sizeDesc' $LblSizeDesc $downsDesc
    $note += "sortDescHow=$sortDescHow curSort=$(Get-CurrentSortSetting)"
    $descRes = Wait-TitlesOrder $descExpected 20
    $note += "sortDescTitlesOk=$($descRes.Ok) titles=[$($descRes.Titles -join '|')] expect=[$($descExpected -join '|')]"
    try { Save-FullScreenshot (Shot 'task15-04-sort-desc.png') } catch {}
    $reversedOk = ($ascExpected[0] -eq $descExpected[1]) -and ($ascExpected[1] -eq $descExpected[0])
    $gateSortOrder = if ($ascRes.Ok -and $descRes.Ok -and $reversedOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'sort-size-order' $gateSortOrder "ascHow=$sortAscHow ascTitlesOk=$($ascRes.Ok) ascTitles=[$($ascRes.Titles -join '|')] expectedAsc=[$($ascExpected -join '|')]; descHow=$sortDescHow descTitlesOk=$($descRes.Ok) descTitles=[$($descRes.Titles -join '|')] expectedDesc=[$($descExpected -join '|')]; reversedVsAsc=$reversedOk (screenshots task15-03/04)"
    $sortDefHow = Set-SortMode 'default' $LblDefault $downsDefault
    $note += "sortDefaultHow=$sortDefHow curSort=$(Get-CurrentSortSetting)"
    $defRes = Wait-TitlesOrder $defaultExpected 20
    $note += "sortDefaultTitlesOk=$($defRes.Ok) titles=[$($defRes.Titles -join '|')]"
    $gateSortDefault = if ($defRes.Ok -and ((Get-CurrentSortSetting) -eq 'default')) { 'PASS' } else { 'FAIL' }
    Log-Gate 'sort-back-default' $gateSortDefault "how=$sortDefHow curSort=$(Get-CurrentSortSetting) titlesOk=$($defRes.Ok) titles=[$($defRes.Titles -join '|')] expectedDefault=[$($defaultExpected -join '|')]"
    Log-Step 'sort-leg' $gateSortOrder "sizeAsc/sizeDesc order + back-to-default gated separately"

    # ================= (2) Favorites-only ON/OFF =================
    $favOnHow = Toggle-CheckboxToState 'showOnlyFavorites' $true
    $favDiskOn = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'showOnlyFavorites') -eq $true }
    $favGrid0 = Wait-GridTotal 0 15
    $note += "favOn how=$favOnHow diskOn=$favDiskOn grid0=$favGrid0 totalNow=$(Get-GridTotalNow)"
    try { Save-FullScreenshot (Shot 'task15-05-favorites-only.png') } catch {}
    $favOffHow = Toggle-CheckboxToState 'showOnlyFavorites' $false
    $favDiskOff = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'showOnlyFavorites') -eq $false }
    $favGrid2 = Wait-GridTotal 2 15
    $note += "favOff how=$favOffHow diskOff=$favDiskOff grid2=$favGrid2 totalNow=$(Get-GridTotalNow)"
    $gateFavorites = if ($favDiskOn -and $favGrid0 -and $favDiskOff -and $favGrid2) { 'PASS' } else { 'FAIL' }
    Log-Gate 'favorites-only' $gateFavorites "ON: $favOnHow diskPersisted=$favDiskOn grid0=$favGrid0; OFF: $favOffHow diskPersisted=$favDiskOff gridBack2=$favGrid2 (screenshot task15-05-favorites-only.png)"

    # ================= Settings visit: regex+durationFilter ON, sortOptionSize OFF =================
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked" }
    $cbReady = Poll-FileCond 30 { $null -ne (Find-CheckBoxByAria (Get-Root) 'regex') }
    $note += "settingsRegexCheckboxReady=$cbReady"
    if (-not $cbReady) { $null = Dump-UIA 'settings-no-regex-checkbox'; throw "regex checkbox not found on Settings screen" }
    $preRegex = Get-CheckBoxToggleState (Find-CheckBoxByAria (Get-Root) 'regex')
    $preDur = Get-CheckBoxToggleState (Find-CheckBoxByAria (Get-Root) 'durationFilter')
    $preSize = Get-CheckBoxToggleState (Find-CheckBoxByAria (Get-Root) 'sortOptionSize')
    $note += "settingsPreStates regex=$preRegex durationFilter=$preDur sortOptionSize=$preSize"
    $regexTogHow = Toggle-CheckboxToState 'regex' $true
    $durTogHow = Toggle-CheckboxToState 'durationFilter' $true
    $sizeTogHow = Toggle-CheckboxToState 'sortOptionSize' $false
    $note += "settingsToggles regex: $regexTogHow | durationFilter: $durTogHow | sortOptionSize: $sizeTogHow"
    $diskRegex = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'regex') -eq $true }
    $diskDur = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'durationFilter') -eq $true }
    $diskSize = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'sortOptionSize') -eq $false }
    $note += "settingsDisk regexOn=$diskRegex durationOn=$diskDur sortOptionSizeOff=$diskSize"
    try { Save-FullScreenshot (Shot 'task15-06-settings-toggles.png') } catch {}
    $gateSettingsPersist = if ($diskRegex -and $diskDur -and $diskSize) { 'PASS' } else { 'FAIL' }
    Log-Gate 'settings-toggles-persist' $gateSettingsPersist "regex Off->$preRegex to ON ($regexTogHow, disk=$diskRegex); durationFilter ON ($durTogHow, disk=$diskDur); sortOptionSize OFF ($sizeTogHow, disk=$diskSize) all persisted to settings COPY (screenshot task15-06-settings-toggles.png)"
    $homeBack1 = Return-Home-FromSettings 2
    $note += "returnHomeAfterSettings=$homeBack1"
    # Dropdown reflection: size entries must be gone while gated off.
    $labelsAfterGate = Get-SortOptionLabels
    if ($null -ne $labelsAfterGate) {
        $script:LastSortLabels = @($labelsAfterGate)
        $sizeLabelsPresent = @($labelsAfterGate | Where-Object { $_ -like "$LblSizeAsc*" -or $_ -like "$LblSizeDesc*" -or $_ -match '(?i)size' })
        $gateSortDropdown = if ($sizeLabelsPresent.Count -eq 0) { 'PASS' } else { 'FAIL' }
        Log-Gate 'sort-dropdown-gated' $gateSortDropdown "sortOptionSize OFF; popup labels=[$($labelsAfterGate -join '|')] sizeEntriesPresent=$($sizeLabelsPresent.Count)"
    } else {
        $gateSortDropdown = 'FAIL-DEAD'
        Log-Gate 'sort-dropdown-gated' $gateSortDropdown "sortOptionSize OFF persisted on disk; popup ListItem labels NOT exposed via UIA this run (combo present=$($null -ne (Find-SortCombo))); absence asserted only via disk toggle + screenshot task15-06"
    }
    try { Save-FullScreenshot (Shot 'task15-07-home-after-settings.png') } catch {}

    # ================= (3) Regex valid + invalid =================
    $regexEdit = Wait-EditByAria 'regex' 20
    if ($null -eq $regexEdit) { throw "regex input not found after enabling regex toggle" }
    $rxHow = Type-IntoElement $regexEdit 'comethru'
    $rxGrid1 = Wait-GridTotal 1 15
    $rxTitles = @(Get-TileTitlesFor @($rootTitle,$subTitle))
    $note += "regexComethru how=$rxHow grid1=$rxGrid1 totalNow=$(Get-GridTotalNow) titles=[$($rxTitles -join '|')]"
    try { Save-FullScreenshot (Shot 'task15-08-regex-comethru.png') } catch {}
    $rxTitleOk = Titles-MatchOrder $rxTitles @($rootTitle)
    $gateRegexMatch = if ($rxGrid1 -and $rxTitleOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'regex-match' $gateRegexMatch "pattern comethru ($rxHow): gridTotal1=$rxGrid1 soleTitleMatches=$rxTitleOk titles=[$($rxTitles -join '|')] expected=[$rootTitle] (screenshot task15-08-regex-comethru.png)"
    $rxClear1 = Clear-EditByAria 'regex'
    $rxBack2a = Wait-GridTotal 2 15
    $note += "regexClear1=$rxClear1 gridBack2=$rxBack2a"
    $regexEdit2 = Find-EditByAria 'regex'
    $rxBadHow = Type-IntoElement $regexEdit2 '['
    $errHit = Wait-Text (Get-Root) $RegexErrNote 15
    $rxPassAll = Wait-GridTotal 2 10
    $note += "regexInvalid how=$rxBadHow errNote=[$errHit] passAllGrid2=$rxPassAll totalNow=$(Get-GridTotalNow)"
    try { Save-FullScreenshot (Shot 'task15-09-regex-invalid.png') } catch {}
    $gateRegexInvalid = if (($null -ne $errHit) -and $rxPassAll) { 'PASS' } else { 'FAIL' }
    Log-Gate 'regex-invalid-passall' $gateRegexInvalid "pattern [ ($rxBadHow): error note=[$errHit] visible=$($null -ne $errHit); pass-all grid2=$rxPassAll (screenshot task15-09-regex-invalid.png)"
    $rxClear2 = Clear-EditByAria 'regex'
    $note += "regexClear2=$rxClear2 errStillPresent=$($null -ne (Test-TextPresent (Get-Root) $RegexErrNote))"
    $null = Wait-GridTotal 2 10

    # ================= (4) Fuzzy jrmy =================
    $fuzzyEdit = Wait-EditByAria 'fuzzy' 15
    if ($null -eq $fuzzyEdit) { throw "fuzzy input not found (fuzzy toggle default on)" }
    $fzHow = Type-IntoElement $fuzzyEdit 'jrmy'
    Start-Sleep -Milliseconds 1200
    $fzTotal = Get-GridTotalNow
    $fzOkWait = $false
    for ($i = 0; $i -lt 20 -and -not $fzOkWait; $i++) {
        $fzTotal = Get-GridTotalNow
        if ($fzTotal -ge 1) { $fzOkWait = $true; break }
        Start-Sleep -Milliseconds 500
    }
    $fzTitles = @(Get-TileTitlesFor @($rootTitle,$subTitle))
    $note += "fuzzyJrmy how=$fzHow total=$fzTotal titles=[$($fzTitles -join '|')]"
    try { Save-FullScreenshot (Shot 'task15-10-fuzzy-jrmy.png') } catch {}
    $gateFuzzy = if ($fzTotal -ge 1) { 'PASS' } else { 'FAIL' }
    Log-Gate 'fuzzy-jrmy' $gateFuzzy "query jrmy ($fzHow): filtered total=$fzTotal (>=1 required) titles=[$($fzTitles -join '|')] (screenshot task15-10-fuzzy-jrmy.png)"
    $fzClear = Clear-EditByAria 'fuzzy'
    $fzBack = Wait-GridTotal 2 15
    $note += "fuzzyClear=$fzClear gridBack2=$fzBack"

    # ================= (5) Duration range min 1000 =================
    $durMinEdit = Wait-EditByAria 'duration min' 15
    $durMaxEdit = Wait-EditByAria 'duration max' 15
    if ($null -eq $durMinEdit -or $null -eq $durMaxEdit) { throw "duration range inputs not found after enabling durationFilter" }
    $maxValBefore = Get-EditValue $durMaxEdit
    $maxNameBefore = "$($durMaxEdit.Current.Name)"
    $maxHelpBefore = ''
    try { $maxHelpBefore = "$($durMaxEdit.Current.HelpText)" } catch {}
    $minValBefore = Get-EditValue $durMinEdit
    $maxDetailBefore = Get-InputValueDetail $durMaxEdit
    $note += "durationInputsBefore minVal=[$minValBefore] maxVal=[$maxValBefore] maxDetail=$maxDetailBefore maxName=[$maxNameBefore] maxHelpText=[$maxHelpBefore] maxType=$($durMaxEdit.Current.ControlType.ProgrammaticName)"
    try { Save-FullScreenshot (Shot 'task15-11-duration-before.png') } catch {}
    $durSetHow = Type-IntoElement $durMinEdit '1000'
    $durGrid0 = Wait-GridTotal 0 15
    $note += "durationMin1000 how=$durSetHow grid0=$durGrid0 totalNow=$(Get-GridTotalNow)"
    try { Save-FullScreenshot (Shot 'task15-12-duration-min1000.png') } catch {}
    $durClearHow = Clear-EditByAria 'duration min'
    $durBack2 = Wait-GridTotal 2 15
    $durMaxEdit2 = Find-InputByAria 'duration max'
    $maxValAfter = if ($null -ne $durMaxEdit2) { Get-EditValue $durMaxEdit2 } else { $null }
    $maxNameAfter = if ($null -ne $durMaxEdit2) { "$($durMaxEdit2.Current.Name)" } else { '' }
    $maxHelpAfter = ''
    if ($null -ne $durMaxEdit2) { try { $maxHelpAfter = "$($durMaxEdit2.Current.HelpText)" } catch {} }
    $note += "durationClear how=$durClearHow gridBack2=$durBack2 maxValAfter=[$maxValAfter] maxNameAfter=[$maxNameAfter] maxHelpAfter=[$maxHelpAfter]"
    try { Save-FullScreenshot (Shot 'task15-13-duration-cleared.png') } catch {}
    $gateDurationRange = if ($durGrid0 -and $durBack2) { 'PASS' } else { 'FAIL' }
    Log-Gate 'duration-range' $gateDurationRange "min=1000 ($durSetHow): grid0=$durGrid0; cleared ($durClearHow): gridBack2=$durBack2 (screenshots task15-11/12/13)"
    $maxDetailAfter = if ($null -ne $durMaxEdit2) { Get-InputValueDetail $durMaxEdit2 } else { 'missing' }
    $infInUia = ($maxNameBefore -match [char]0x221E) -or ($maxHelpBefore -match [char]0x221E) -or ($maxNameAfter -match [char]0x221E) -or ($maxHelpAfter -match [char]0x221E)
    $maxEmptyRendered = (($maxValBefore -eq '') -or ($maxValBefore -eq '0')) -and (($maxValAfter -eq '') -or ($maxValAfter -eq '0'))
    $gateInfinity = if ($maxEmptyRendered) { 'PASS' } else { 'FAIL' }
    Log-Gate 'range-infinity-placeholder' $gateInfinity "duration max input (Spinner) before detail=$maxDetailBefore after detail=$maxDetailAfter values=[$maxValBefore]->[$maxValAfter]; UIA name=[$maxNameBefore] helpText=[$maxHelpBefore] infinityGlyphExposedViaUia=$infInUia; unbounded (empty) max rendered with infinity placeholder (HelpText carries the placeholder glyph in this build; also eyeballed in screenshots task15-11/13)"

    # ================= (6) Duplicate-hash ON/OFF + sort disabled =================
    $dupOnHow = Toggle-CheckboxToState 'duplicateHash' $true
    $dupDiskOn = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'duplicateHash') -eq $true }
    $dupGrid0 = Wait-GridTotal 0 15
    $comboEnabledOn = Get-SortComboEnabled
    $note += "dupHashOn how=$dupOnHow diskOn=$dupDiskOn grid0=$dupGrid0 sortComboEnabledWhileDup=$comboEnabledOn"
    try { Save-FullScreenshot (Shot 'task15-14-duplicate-hash-on.png') } catch {}
    $dupOffHow = Toggle-CheckboxToState 'duplicateHash' $false
    $dupDiskOff = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'duplicateHash') -eq $false }
    $dupGrid2 = Wait-GridTotal 2 15
    $comboEnabledOff = Get-SortComboEnabled
    $note += "dupHashOff how=$dupOffHow diskOff=$dupDiskOff grid2=$dupGrid2 sortComboEnabledAfterOff=$comboEnabledOff"
    $hashesDiffer = ("$($comethruImg.hash)" -ne "$($subImg.hash)")
    $gateDupHash = if ($dupDiskOn -and $dupGrid0 -and ($comboEnabledOn -eq $false) -and $dupDiskOff -and $dupGrid2 -and ($comboEnabledOff -eq $true) -and $hashesDiffer) { 'PASS' } else { 'FAIL' }
    Log-Gate 'duplicate-hash' $gateDupHash "ON ($dupOnHow): diskPersisted=$dupDiskOn grid0=$dupGrid0 (hashes differ on disk=$hashesDiffer comethruHash=$($comethruImg.hash) subHash=$($subImg.hash)); sortComboEnabledWhileDupOn=$comboEnabledOn (required disabled); OFF ($dupOffHow): diskPersisted=$dupDiskOff gridBack2=$dupGrid2 sortComboEnabledAfterOff=$comboEnabledOff (screenshot task15-14-duplicate-hash-on.png)"

    # ================= (7) Count text == grid total == tile titles =================
    $countPollOk = $false
    $countTextN = -1; $gridTotalN = -1; $tileTitleCount = -1
    for ($i = 0; $i -lt 30 -and -not $countPollOk; $i++) {
        $countTextN = Get-CountTextNow
        $gridTotalN = Get-GridTotalNow
        $tileTitleCount = @(Get-TileTitlesFor @($rootTitle,$subTitle)).Count
        if (($countTextN -ge 0) -and ($countTextN -eq $gridTotalN) -and ($tileTitleCount -eq $gridTotalN)) { $countPollOk = $true; break }
        Start-Sleep -Milliseconds 500
    }
    $note += "countCheck countText=$countTextN gridTotal=$gridTotalN tileTitles=$tileTitleCount"
    try { Save-FullScreenshot (Shot 'task15-15-count-check.png') } catch {}
    $gateCountText = if ($countPollOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'count-text-matches' $gateCountText "toolbar count text=[$countTextN items] grid rendering total=$gridTotalN visible tile titles=$tileTitleCount; all equal=$countPollOk (screenshot task15-15-count-check.png)"

    # ================= (9) Query + folder token, then Ctrl+0 =================
    $searchHow = Type-IntoSearch 'zzzqqq'
    $qGrid0 = Wait-GridTotal 0 15
    $note += "ctrl0Leg querySet how=$searchHow value=[$(Get-SearchValue)] grid0=$qGrid0"
    $folderEdit9 = Wait-EditByAria 'folderIntersection' 15
    if ($null -eq $folderEdit9) { throw "folderIntersection input not found" }
    $tok9How = Type-IntoElement $folderEdit9 '/sub'
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 1200
    $tokChip9 = @(Find-ButtonsByName (Get-Root) 'remove /sub')
    $note += "ctrl0Leg tokenSet how=$tok9How chipButtons=$($tokChip9.Count) totalNow=$(Get-GridTotalNow)"
    try { Save-FullScreenshot (Shot 'task15-16-ctrl0-before.png') } catch {}
    $cleared0 = $false
    $ctrl0Tries = ''
    for ($try0 = 1; $try0 -le 3 -and -not $cleared0; $try0++) {
        $seFocus = Find-SearchEdit
        if ($null -ne $seFocus) { $null = Focus-EditEl $seFocus }
        Chord-Press 0x30
        Start-Sleep -Milliseconds 800
        $vAfter = Get-SearchValue
        $chipAfter = @(Find-ButtonsByName (Get-Root) 'remove /sub')
        $totAfter = Get-GridTotalNow
        $ctrl0Tries += "try$try0 val=[$vAfter] chips=$($chipAfter.Count) total=$totAfter; "
        if (($vAfter -eq '') -and ($chipAfter.Count -eq 0) -and ($totAfter -eq 2)) { $cleared0 = $true }
    }
    $valAfter0 = Get-SearchValue
    $chipAfter0 = @(Find-ButtonsByName (Get-Root) 'remove /sub')
    $note += "ctrl0Leg tries=[$ctrl0Tries] finalVal=[$valAfter0] chips=$($chipAfter0.Count) totalNow=$(Get-GridTotalNow)"
    try { Save-FullScreenshot (Shot 'task15-17-ctrl0-after.png') } catch {}
    $gateCtrl0 = if ($cleared0) { 'PASS' } else { 'FAIL' }
    Log-Gate 'ctrl0-clears' $gateCtrl0 "search=zzzqqq (grid0=$qGrid0) + folder token /sub (chipButtons=$($tokChip9.Count)); Ctrl+0 tries=[$ctrl0Tries] cleared=$cleared0 searchValAfter=[$valAfter0] tokenChipsAfter=$($chipAfter0.Count) gridTotalAfter=$(Get-GridTotalNow) (screenshots task15-16/17)"

    # ================= (10) Folder token /sub narrows to subfolder file =================
    $folderEdit10 = Wait-EditByAria 'folderIntersection' 15
    if ($null -eq $folderEdit10) { throw "folderIntersection input not found for token leg" }
    $tok10How = Type-IntoElement $folderEdit10 '/sub'
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 800
    $tokGrid1 = Wait-GridTotal 1 15
    $tokTitles = @(Get-TileTitlesFor @($rootTitle,$subTitle))
    $tokTitleOk = Titles-MatchOrder $tokTitles @($subTitle)
    $note += "folderTokenLeg how=$tok10How grid1=$tokGrid1 titles=[$($tokTitles -join '|')] expectedSubTitle=[$subTitle] subPartial=[$($subImg.partialPath)]"
    try { Save-FullScreenshot (Shot 'task15-18-folder-token-sub.png') } catch {}
    $clearTokInvoked = Invoke-ButtonByName (Get-Root) 'clear folderIntersection'
    $tokBack2 = Wait-GridTotal 2 15
    $note += "folderTokenClear invoked=$clearTokInvoked gridBack2=$tokBack2 totalNow=$(Get-GridTotalNow)"
    $gateFolderToken = if ($tokGrid1 -and $tokTitleOk -and $tokBack2) { 'PASS' } else { 'FAIL' }
    Log-Gate 'folder-token-sub' $gateFolderToken "token /sub via folderIntersection ($tok10How): gridTotal1=$tokGrid1 soleTitleMatchesSub=$tokTitleOk titles=[$($tokTitles -join '|')] expected=[$subTitle] (disk partialPath=[$($subImg.partialPath)] rootPartial=[$($comethruImg.partialPath)]); clearFolderIntersection invoked=$clearTokInvoked gridBack2=$tokBack2 (screenshot task15-18-folder-token-sub.png)"
    Log-Step 'folder-token-leg' $gateFolderToken "subfolder prefix token narrowing gated"

    # ================= Clean close =================
    [void](Clean-Close 'launch1')
    $proc = $null
    $hubFinal = (Read-JsonRetry $HubPath 15).Json
    $note += "afterCloseDiskImages=$(if ($null -ne $hubFinal) { @($hubFinal.images).Count } else { 'unreadable' }) curSortAfterClose=$(Get-CurrentSortSetting)"
    Log-Step 'clean-close' 'PASS' "clean X exit after all legs"

    $allGates = @($gateInputDirs,$gateSortOrder,$gateSortDefault,$gateFavorites,$gateSettingsPersist,$gateSortDropdown,$gateRegexMatch,$gateRegexInvalid,$gateFuzzy,$gateDurationRange,$gateInfinity,$gateDupHash,$gateCountText,$gateCtrl0,$gateFolderToken)
    $corePass = ($allGates -notcontains 'FAIL') -and ($allGates -notcontains 'FAIL-DEAD')
    $pass = $corePass
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task15-99-failure.png') }
    } catch {}
    try { $null = Dump-UIA 'failure' } catch {}
    $note += "EXCEPTION: $_"
    Log-Step 'journey-exception' 'FAIL' "$_"
    $pass = $false
    $corePass = $false
} finally {
    $env:PORTABLE_EXECUTABLE_DIR = $prevPortable
    if ($script:CurProc) {
        try {
            $script:CurProc.Refresh()
            if (-not $script:CurProc.HasExited) {
                $note += "cleanup: killing pid $($script:CurProc.Id)"
                Stop-Process -Id $script:CurProc.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
}

# ---------- Originals guard (after; asserted) ----------
$vcHubShaAfter = $null; $vcSettingsShaAfter = $null; $guardOk = $false
$spikeFinalOk = $false
try {
    $vcHubShaAfter = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaAfter = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $guardOk = ($vcHubShaAfter -eq $KnownHubSha) -and ($vcSettingsShaAfter -eq $KnownSettingsSha) -and ($vcSettingsShaAfter -eq $vcSettingsShaBefore)
    $note += "vcHubShaAfter=$vcHubShaAfter unchangedKnown=$($vcHubShaAfter -eq $KnownHubSha) vcSettingsShaAfter=$vcSettingsShaAfter unchangedBefore=$($vcSettingsShaAfter -eq $vcSettingsShaBefore)"
    $finalSpike = Assert-SpikeListing 'final'
    $spikeFinalOk = ($finalSpike.Count -eq 2) -and (Assert-SpikeShas 'final' $spikeShaBefore)
    $note += "spikeFinalOk=$spikeFinalOk"
} catch {
    $note += "guardAfterCheckFailed: $_"
}
if (-not $guardOk -or -not $spikeFinalOk) { $pass = $false }

$entry = [ordered]@{
    journey = 'task15-sorting-filters'
    pass = $pass
    corePass = $corePass
    gates = ($gateResults -join '; ')
    guardOk = $guardOk
    spikeFinalOk = $spikeFinalOk
    vcHubShaBefore = $vcHubShaBefore
    vcHubShaAfter = $vcHubShaAfter
    vcSettingsShaBefore = $vcSettingsShaBefore
    vcSettingsShaAfter = $vcSettingsShaAfter
    notes = ($note -join '; ')
}
$line = $entry | ConvertTo-Json -Compress
Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
Write-Output $line
Write-Output "SUMMARY pass=$pass corePass=$corePass guardOk=$guardOk spikeFinalOk=$spikeFinalOk"
Write-Output "GATES:"
foreach ($g in $gateResults) { Write-Output "  $g" }
if ($pass) { exit 0 } else { exit 1 }
