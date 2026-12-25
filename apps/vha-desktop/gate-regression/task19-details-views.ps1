# Task 19 (Phase 3 slice 11): GUI verification of the Details /
# Details2 view modes (toolbar + Ctrl+4/Ctrl+5 activation, both
# rows show thumbnail + row MetaEditor, stars set via a ROW editor
# persisted to disk, Details2 two-column geometry, return to
# Thumbnail intact, details-PANE year spot-check as the extraction
# regression) on throwaway fixture COPIES.
#
# Fixture: a wizard-created hub from COPIES of the two designated
# dioxus-spike-videos mp4s placed FLAT in a fresh temp source dir
# (so the rename legs can only ever touch those copies). The spike
# folder itself is only LISTED and READ (copied); listing (exactly
# 2 mp4s + 0 jpg) and per-file SHA-256 asserted before/after. The
# app runs against a fresh temp portable settings COPY via
# PORTABLE_EXECUTABLE_DIR. After the wizard import the copy hub
# inputDirs is asserted to be exactly the scenario source dir
# string BEFORE any rename leg.
#
# Journey (single launch; core gates recorded PASS/FAIL honestly,
# infrastructure failures throw; probes b/c/d are Log-Obs and are
# excluded from corePass; probe a's no-wrong-item-commit part is a
# core safety gate):
#   wizard hub (2 items) -> Thumbnail baseline -> SETUP: pane
#   rename of A to RenamedDetails (short collision target for
#   probe d; copy file only) -> SETUP: Settings showVideoNotes ON
#   (persisted to the settings COPY, so the notes textarea exists
#   in rows + pane for the fit probe) -> Details via TOOLBAR
#   (gate: both rows show thumb img + row editor edits, mapped
#   by fileName anchors left of the details pane) -> back to
#   Thumbnail, click a tile, Ctrl+4 (keybd_event 0x34; toolbar
#   fallback if the chord does not dispatch) -> probe (c) scrub:
#   hover the EDITOR half of row A (no click) and record the
#   tile state -> probe (b) fit, Details half: UIA rects of
#   stars row / year / tag input / notes vs the per-mode fixed
#   row band (Details 390 / Details2 440 CSS px, synced with the
#   home.rs DETAILS_ROW_H/DETAILS2_ROW_H constants; band top is
#   wrapper-derived from the row thumbnail image rect)
#   (+ screenshot eyeball) -> ROW stars: click row A's star 4.5
#   button (real mouse) => copy .vha2 re-read by hash stars==4.5
#   -> probe (a) row-to-row tags: type a tag draft in row A's
#   tag input WITHOUT Enter, then interact with row B's tag
#   input and submit there => record displacement (A's draft
#   slot replaced by B's semantics; the gate predicate REQUIRES
#   valAAfterB == "" so displacement is encoded, not just noted)
#   and assert NO wrong-item commit on disk (B gains only B's
#   submitted tag; A gains neither) -> Ctrl+5 (0x35; toolbar
#   fallback) -> Details2 geometry: both items' anchors in ONE
#   row band via UIA rects (gate) -> Details2 RIGHT-column
#   operability (core gates): star 3.5 + year 1999 typed via
#   B's ROW editor in the right (long-path) column => disk
#   changes hash-matched to B, A unchanged -> probe (b) fit,
#   Details2 half-width snapshot ->
#   toolbar back to Details (1 column) -> probe (d): select B,
#   trigger a collision rename in B's ROW editor (rename B to
#   RenamedDetails = A's current name) and record whether the
#   error note shows in the row editor only (expected after the
#   fix-wave source scoping) or also mirrors in the same-item
#   details PANE (FAIL) -> fix-wave-2 probe E1: real double-click
#   on a word in B's ROW rename input + notes textarea =>
#   item must NOT open (no new process/player, details rows
#   intact, disk fileName/timesPlayed unchanged) -> fix-wave-2
#   probe E2: batch mode ON, select A only via row thumb, then
#   click into B's ROW tag input => batch count unchanged
#   (batch bar "1 <selected suffix>"), type a tag + Enter via B's row editor =>
#   applied to the originally selected set {A} only (disk by
#   hash, B gains nothing) -> toolbar back to
#   Thumbnail intact (gate) -> details PANE spot-check: set
#   year 2001 via the pane year input => disk year==2001
#   (extraction regression; gate) -> clean X exit; guarded
#   original SHAs asserted before/after in-script.
# Originals guarded: the guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; the path
# used is logged) must keep SHA-256 2BBF4BD6...04B, and its
# portable/settings.json must stay 49386FF0...24F.
# Downloads\aniota is never opened or scanned.
# Evidence (JSONL + screenshots + UIA dumps) -> task19-out/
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
$SelSuffix   = JP @(0x4EF6,0x9078,0x629E,0x4E2D)                                    # batch bar "<n> selected" suffix
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$BtnThumb    = JP @(0x30B5,0x30E0,0x30CD,0x30A4,0x30EB)
$BtnDetails  = JP @(0x8A73,0x7D30,0x8868,0x793A)
$BtnDetails2 = JP @(0x8A73,0x7D30,0x8868,0x793A,0xFF08,0x32,0x5217,0xFF09)
$BtnBatch   = JP @(0x30D0,0x30C3,0x30C1,0x30E2,0x30FC,0x30C9)
$DetailsHead = JP @(0x8A73,0x7D30)
$StarWord    = JP @(0x30B9,0x30BF,0x30FC)
$YearAria    = JP @(0x5E74)
$NotesAria   = JP @(0x30E1,0x30E2)
$RenameAria  = JP @(0x540D,0x524D,0x3092,0x5909,0x66F4)
$AddTagAria  = JP @(0x30BF,0x30B0,0x3092,0x8FFD,0x52A0)
$ErrExists   = JP @(0x65E2,0x306B,0x5B58,0x5728,0x3057,0x307E,0x3059)
$NeedleGrid2 = '0-2 / 2'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$KnownSettingsSha = '49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F'
$SpikeDir    = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubName     = 'dioxus task19 hub'
$NewCleanName = 'RenamedDetails'
$DraftTagA   = 'draftAonly19'
$TagB        = 'tagBonly19'
$BatchTag    = 'batchTag19'
$PaneYear    = '2001'
# Per-mode fixed row heights (CSS px), synced with home.rs
# DETAILS_ROW_H / DETAILS2_ROW_H (fix wave: was a shared 300).
$DetailsRowH = 390
$Details2RowH = 440

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task19-out'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-task19-src'
$HubOut   = Join-Path $env:TEMP 'opencode\dioxus-task19-hub-out'
$HubPath  = Join-Path $HubOut "$HubName.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task19-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task19-details-views-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT19 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T19 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT19 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
}
"@

$script:Hwnd = [IntPtr]::Zero
$script:CurProc = $null
$script:HashA = $null
$script:HashB = $null
$script:DpiScale = 1.25
$script:FitDetails = ''
$script:FitDetailsOk = $false
$script:FitDetails2 = ''
$script:FitDetails2Ok = $false
$note = @()
$stepLog = @()
$gateResults = @()
$obsResults = @()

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
function Log-Obs([string]$gate, [string]$result, [string]$detail) {
    $line = "obs=$gate result=$result $detail"
    $script:obsResults += $line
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
    $r = New-Object RECT19
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T19]::GetWindowRect($script:Hwnd, [ref]$r) }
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
function Find-ButtonsExact($root, [string]$name) {
    $out = @()
    foreach ($b in (Get-Buttons $root)) {
        try { if ($b.Current.Name -eq $name) { $out += $b } } catch {}
    }
    return $out
}
function Element-Center($el) {
    $r = $el.Current.BoundingRectangle
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = $r.Width; H = $r.Height }
}
function Ensure-Foreground {
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([Win32T19]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T19]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T19]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T19]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T19]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-DoubleClickAt([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T19]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 70
    [Win32T19]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [Win32T19]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 70
    [Win32T19]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    return "dblclick=$x,$y"
}
function Get-BatchSelectedCount {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            $n = "$($el.Current.Name)"
            if ($n -match ('^(\d+) ' + [regex]::Escape($SelSuffix) + '$')) { return [int]$Matches[1] }
        } catch {}
    }
    return -1
}
function Mouse-WheelAt([int]$x, [int]$y, [int]$notches) {
    Ensure-Foreground
    Mouse-Move $x $y
    Start-Sleep -Milliseconds 200
    for ($i = 0; $i -lt [Math]::Abs($notches); $i++) {
        $dwData = if ($notches -ge 0) { [uint32](65416 * 65536) } else { [uint32](120 * 65536) }
        [Win32T19]::mouse_event(0x0800, 0, 0, $dwData, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 150
    }
    Start-Sleep -Milliseconds 500
}
function Key-Down([byte]$vk) { [Win32T19]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T19]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Chord-Press([byte]$vk) {
    # Ctrl+<vk> via keybd_event (task18 precedent).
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
function Invoke-ButtonExact([string]$name) {
    # Exact-name toolbar buttons (Details vs Details2 and
    # Thumbnail vs the pane replace button are substring
    # neighbours, so Contains-matching is unsafe here).
    for ($attempt = 0; $attempt -lt 6; $attempt++) {
        $r = Get-Root
        if ($null -eq $r) { Start-Sleep -Milliseconds 400; continue }
        $found = @(Find-ButtonsExact $r $name)
        if ($found.Count -ge 1) {
            try {
                $null = Scroll-IntoView $found[0]
                Start-Sleep -Milliseconds 250
                $r2 = Get-Root
                $found2 = @(Find-ButtonsExact $r2 $name)
                if ($found2.Count -ge 1) { $found[0] = $found2[0] }
                Invoke-Element $found[0]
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
        if ($null -ne $dlg2) { [void][Win32T19]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT19
    [void][Win32T19]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T19]::SetForegroundWindow($h)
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
    $visibleAtMax = [Win32T19]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T19]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T19]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
    }
    $wr = Get-WindowRectSafe
    $note += "launchMaximize visibleBefore=$visibleAtMax rect=$($wr.Left),$($wr.Top)-$($wr.Right),$($wr.Bottom)"
    # DPI scale (CSS -> physical px), task18 method.
    $dpiSys = -1; $dpiPng = -1; $dpiGfx = -1
    try { $dpiSys = [double][Win32T19]::GetDpiForSystem() } catch {}
    try {
        $gfx = [System.Drawing.Graphics]::FromHwnd($h)
        $dpiGfx = [double]$gfx.DpiX
        $gfx.Dispose()
    } catch {}
    try {
        $tmpDpi = Join-Path $OutDir ("dpi-" + [guid]::NewGuid().ToString('N') + ".png")
        Save-FullScreenshot $tmpDpi
        $bmpD = [System.Drawing.Bitmap]::FromFile($tmpDpi)
        $dpiPng = [double]$bmpD.HorizontalResolution
        $bmpD.Dispose()
        Remove-Item $tmpDpi -Force -ErrorAction SilentlyContinue
    } catch {}
    if ($dpiPng -gt 100) { $script:DpiScale = $dpiPng / 96.0 }
    elseif ($dpiSys -gt 100) { $script:DpiScale = $dpiSys / 96.0 }
    elseif ($dpiGfx -gt 100) { $script:DpiScale = $dpiGfx / 96.0 }
    else { $script:DpiScale = 1.25 }
    if ($script:DpiScale -lt 0.9 -or $script:DpiScale -gt 2.6) { $script:DpiScale = 1.25 }
    $note += "dpiScale=$($script:DpiScale) (candidates: pngDpi=$dpiPng sysDpi=$dpiSys gfxDpi=$dpiGfx)"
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
            $json = Get-Content $path -Raw -Encoding UTF8 | ConvertFrom-Json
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
        $j = Get-Content $settingsPath -Raw -Encoding UTF8 | ConvertFrom-Json
        if ($null -eq $j.buttonSettings) { return $null }
        $prop = $j.buttonSettings.PSObject.Properties[$key]
        if ($null -eq $prop -or $null -eq $prop.Value.toggled) { return $null }
        return [bool]$prop.Value.toggled
    } catch { return $null }
}
function Get-DiskImageByHash([string]$hash) {
    try {
        $j = Get-Content $HubPath -Raw -Encoding UTF8 | ConvertFrom-Json
        foreach ($im in @($j.images)) {
            if ("$($im.hash)" -eq $hash) { return $im }
        }
    } catch {}
    return $null
}
function Get-DiskFieldState([string]$hash, [string]$field) {
    $im = Get-DiskImageByHash $hash
    if ($null -eq $im) { return "image-missing" }
    $prop = $im.PSObject.Properties[$field]
    if ($null -eq $prop) { return "ABSENT" }
    return "present=[$($prop.Value)]"
}
function Get-DiskTagsStr([string]$hash) {
    $im = Get-DiskImageByHash $hash
    if ($null -eq $im) { return "image-missing" }
    $prop = $im.PSObject.Properties['tags']
    if ($null -eq $prop -or $null -eq $prop.Value) { return "(absent/empty)" }
    $arr = @($prop.Value)
    if ($arr.Count -eq 0) { return "(empty)" }
    return ($arr -join '|')
}
function Disk-TagsContain([string]$hash, [string]$tag) {
    $im = Get-DiskImageByHash $hash
    if ($null -eq $im) { return $false }
    $prop = $im.PSObject.Properties['tags']
    if ($null -eq $prop -or $null -eq $prop.Value) { return $false }
    return (@($prop.Value) -contains $tag)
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
function Assert-SpikeShas([string]$when, $beforeMap) {
    $ok = $true
    foreach ($k in $beforeMap.Keys) {
        $now = (Get-FileHash $k -Algorithm SHA256).Hash
        $script:note += "spikeSha-$when path=$k sha=$now unchanged=$($now -eq $beforeMap[$k])"
        if ($now -ne $beforeMap[$k]) { $ok = $false }
    }
    return $ok
}
function Get-HubTitle($img) {
    if ($img.cleanName) { return "$($img.cleanName)" }
    return "$($img.fileName)"
}
function Title-Matches([string]$actual, [string]$expected) {
    $a = $actual.TrimEnd([char]0x2026).Trim()
    $e = $expected.Trim()
    if ($a -eq $e) { return $true }
    if ($a.Length -ge 8 -and $e.StartsWith($a)) { return $true }
    if ($e.Length -ge 8 -and $a.StartsWith($e)) { return $true }
    return $false
}
# ---- grid observation helpers (Thumbnail selection) ----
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
function Get-PaneLeftX {
    $root = Get-Root
    $fallback = 0
    try { $fallback = [int]($root.Current.BoundingRectangle.X + $root.Current.BoundingRectangle.Width * 0.72) } catch {}
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -eq 'ControlType.Text' -and "$($el.Current.Name)" -eq $DetailsHead) {
                return [int]$el.Current.BoundingRectangle.X
            }
        } catch {}
    }
    return $fallback
}
function Get-TileTitleRects {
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
            if ($cy -le ($wrU.Y + 40)) { continue }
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
function Get-TileImages {
    $imgs = @()
    foreach ($img in @(Get-ElementsByType (Get-Root) 'ControlType.Image')) {
        try {
            $r = $img.Current.BoundingRectangle
            if ($r.Width -ge 180 -and $r.Height -ge 90) { $imgs += $img }
        } catch {}
    }
    return @($imgs | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
}
function Scroll-TitleIntoView([string]$title) {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
            if (Title-Matches "$($el.Current.Name)" "$title") {
                $r = $el.Current.BoundingRectangle
                if ($r.Width -gt 0 -and $r.Height -gt 0) {
                    $wrU = (Get-Root).Current.BoundingRectangle
                    $cx = $r.X + $r.Width / 2
                    if ($cx -lt ($wrU.X + $wrU.Width * 0.72)) {
                        $null = Scroll-IntoView $el
                        Start-Sleep -Milliseconds 700
                        return "scrolled-title"
                    }
                }
            }
        } catch {}
    }
    return "title-notfound"
}
function Mouse-Wheel-Up([int]$x, [int]$y, [int]$notches) {
    Ensure-Foreground
    Mouse-Move $x $y
    for ($i = 0; $i -lt $notches; $i++) {
        [Win32T19]::mouse_event(0x0800, 0, 0, [uint32]120, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 120
    }
    Start-Sleep -Milliseconds 500
    return "wheelUp=$notches at=$x,$y"
}
function Select-ItemByDiskImage($img, [string]$label) {
    $title = Get-HubTitle $img
    $fileName = "$($img.fileName)"
    $detail = ''
    for ($attempt = 1; $attempt -le 10; $attempt++) {
        if ($attempt -eq 1 -or $attempt -eq 6) {
            $scHow = Scroll-TitleIntoView $title
            $script:note += "selectItemScroll label=$label attempt$attempt $scHow"
            if ($attempt -eq 6) {
                $wrS = Get-WindowRectSafe
                $wHow = Mouse-Wheel-Up ([int]($wrS.Left + 400)) ([int]($wrS.Top + 300)) 15
                $script:note += "selectItemWheel label=$label $wHow"
                $null = Scroll-TitleIntoView $title
            }
        }
        $rects = @(Get-TileTitleRects)
        $cands = @($rects | Where-Object { Title-Matches "$($_.Name)" "$title" })
        if ($cands.Count -eq 0) {
            $renderY = -100000
            foreach ($el in (Get-AllElements (Get-Root))) {
                try {
                    if ("$($el.Current.Name)" -match '^\d+-\d+ / \d+') { $renderY = [int]$el.Current.BoundingRectangle.Y }
                } catch {}
            }
            $cands = @($rects | Where-Object { $_.W -ge 150 -and $_.Y -gt $renderY })
            $script:note += "selectItemFallback label=$label attempt$attempt renderY=$renderY cands=[$($cands.Name -join '|')]"
            if ($cands.Count -eq 0) {
                $detail = "no-title-match title=[$title] tiles=[$($rects.Name -join '|')]"
                Start-Sleep -Milliseconds 900
                continue
            }
        }
        foreach ($cand in $cands) {
            Mouse-Click $cand.Cx $cand.Cy
            $detail = "attempt$attempt label=$label titleClick=$($cand.Cx),$($cand.Cy) tileText=[$($cand.Name)]"
            $hit = Wait-Text (Get-Root) $fileName 8
            if ($null -ne $hit) { return "$detail detailsFileHit=[$hit]" }
        }
        $script:note += "selectItem attempt$attempt $detail fileName=$fileName not in details yet"
    }
    throw "item $label (title [$title] file [$fileName]) did not select: $detail"
}
# ---- row-editor observation helpers (Details/Details2) ----
# Row editors are the MetaEditor instances INSIDE the grid (left
# of the details pane heading); the pane editor sits right of it.
# Display order = (Y, X) reading order of the fileName anchor
# texts (the editor's file-name line, exact fileName text node).
function Get-RectObj($el) {
    $r = $el.Current.BoundingRectangle
    return [pscustomobject]@{
        Name = "$($el.Current.Name)"; X = [int]$r.X; Y = [int]$r.Y
        W = [int]$r.Width; H = [int]$r.Height
        Cx = [int]($r.X + $r.Width / 2); Cy = [int]($r.Y + $r.Height / 2); El = $el
    }
}
function Get-GridEditsByName([string]$name) {
    $paneLeft = Get-PaneLeftX
    $grid = @(); $pane = @()
    foreach ($e in (Get-Edits (Get-Root))) {
        try {
            if ("$($e.Current.Name)" -ne $name) { continue }
            $o = Get-RectObj $e
            if ($o.Cx -lt $paneLeft) { $grid += $o } else { $pane += $o }
        } catch {}
    }
    return @{
        PaneLeft = $paneLeft
        Grid = @($grid | Sort-Object Y, X)
        Pane = @($pane | Sort-Object Y, X)
    }
}
function Get-GridButtonsExact([string]$name) {
    $paneLeft = Get-PaneLeftX
    $grid = @(); $pane = @()
    foreach ($b in (Find-ButtonsExact (Get-Root) $name)) {
        try {
            $o = Get-RectObj $b
            if ($o.Cx -lt $paneLeft) { $grid += $o } else { $pane += $o }
        } catch {}
    }
    return @{
        PaneLeft = $paneLeft
        Grid = @($grid | Sort-Object Y, X)
        Pane = @($pane | Sort-Object Y, X)
    }
}
function Get-FileAnchorsGrid([string[]]$fileNames) {
    $paneLeft = Get-PaneLeftX
    $out = @()
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
            $n = "$($el.Current.Name)"
            if ($fileNames -notcontains $n) { continue }
            $o = Get-RectObj $el
            if ($o.W -le 0 -or $o.H -le 0) { continue }
            if ($o.Cx -ge $paneLeft) { continue }
            $out += $o
        } catch {}
    }
    return @($out | Sort-Object Y, X)
}
function Get-CurrentFileNames {
    $names = @()
    foreach ($h in @($script:HashA, $script:HashB)) {
        $im = Get-DiskImageByHash $h
        if ($null -ne $im) { $names += "$($im.fileName)" }
    }
    return $names
}
function Get-RowDisplayIndex([string]$targetFile) {
    $anchors = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
    for ($i = 0; $i -lt $anchors.Count; $i++) {
        if ("$($anchors[$i].Name)" -eq $targetFile) { return $i }
    }
    return -1
}
function Describe-RowSnapshot {
    $names = Get-CurrentFileNames
    $anchors = @(Get-FileAnchorsGrid $names)
    $ren = (Get-GridEditsByName $RenameAria).Grid
    $yr = (Get-GridEditsByName $YearAria).Grid
    $tg = (Get-GridEditsByName $AddTagAria).Grid
    $nt = (Get-GridEditsByName $NotesAria).Grid
    $aDesc = @($anchors | ForEach-Object { "[$($_.Name)]@($($_.X),$($_.Y))" })
    return "anchors=$($anchors.Count):$($aDesc -join '|') renameGrid=$($ren.Count) yearGrid=$($yr.Count) tagGrid=$($tg.Count) notesGrid=$($nt.Count)"
}
function Ensure-AnchorVisible([string]$targetFile) {
    $detail = @()
    for ($try = 0; $try -lt 10; $try++) {
        $anchors = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
        $a = $null
        foreach ($c in $anchors) { if ("$($c.Name)" -eq $targetFile) { $a = $c; break } }
        $wr = Get-WindowRectSafe
        if ($null -eq $a) {
            $detail += "try$try anchor-notfound"
            Start-Sleep -Milliseconds 700
            continue
        }
        if ($a.Cy -ge ($wr.Top + 140) -and $a.Cy -le ($wr.Bottom - 90)) {
            $detail += "visible try$try cy=$($a.Cy) winTop=$($wr.Top) winBottom=$($wr.Bottom)"
            return ($detail -join '|')
        }
        $sc = Scroll-IntoView $a.El
        $detail += "try$try scrollIntoView($sc) cy=$($a.Cy)"
        Start-Sleep -Milliseconds 800
        $anchors2 = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
        $a2 = $null
        foreach ($c in $anchors2) { if ("$($c.Name)" -eq $targetFile) { $a2 = $c; break } }
        if ($null -ne $a2 -and $a2.Cy -gt ($wr.Bottom - 90)) {
            Mouse-WheelAt ([int]($wr.Left + 400)) ([int]($wr.Bottom - 90)) 2
            $detail += "wheelDown2 afterScroll cy2=$($a2.Cy)"
        } elseif ($null -ne $a2 -and $a2.Cy -lt ($wr.Top + 140)) {
            Mouse-WheelAt ([int]($wr.Left + 400)) ([int]($wr.Bottom - 90)) (-2)
            $detail += "wheelUp2 afterScroll cy2=$($a2.Cy)"
        }
        Start-Sleep -Milliseconds 500
    }
    return "NOTVISIBLE: $($detail -join '|')"
}
function Test-TwoColumnBand($anchors) {
    if ($anchors.Count -ne 2) { return $false }
    $dy = [Math]::Abs($anchors[0].Y - $anchors[1].Y)
    $dx = [Math]::Abs($anchors[0].X - $anchors[1].X)
    return ($dy -le 25 * [double]$script:DpiScale -and $dx -ge 150 * [double]$script:DpiScale)
}
function Pick-ColumnElem($list, $anchor, [double]$midX) {
    # Column-aware pick (fix wave): in a 2-column band, plain
    # (Y,X) index pairing across element types misassigns when
    # the columns' tops differ by a few px (run-1/run-2 lesson:
    # anchor order by Y need not match year/star order by Y).
    # Filter to the anchor's column side of midX, then closest Y.
    $side = ($anchor.Cx -lt $midX)
    $inCol = @($list | Where-Object { ($_.Cx -lt $midX) -eq $side })
    if ($inCol.Count -eq 0) { return $null }
    if ($inCol.Count -eq 1) { return $inCol[0] }
    return (@($inCol | Sort-Object { [Math]::Abs($_.Y - $anchor.Y) })[0])
}
function Find-RowEditEl([string]$aria, [string]$targetFile) {
    $anchors = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
    $anchor = $null
    foreach ($a in $anchors) { if ("$($a.Name)" -eq $targetFile) { $anchor = $a; break } }
    if ($null -eq $anchor) { return $null }
    $g = (Get-GridEditsByName $aria).Grid
    if (Test-TwoColumnBand $anchors) {
        $midX = ($anchors[0].Cx + $anchors[1].Cx) / 2.0
        $picked = Pick-ColumnElem $g $anchor $midX
        if ($null -ne $picked) { return $picked.El }
        return $null
    }
    $idx = Get-RowDisplayIndex $targetFile
    if ($idx -lt 0 -or $idx -ge $g.Count) { return $null }
    return $g[$idx].El
}
function Find-RowStarEl([string]$buttonName, [string]$targetFile) {
    $anchors = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
    $anchor = $null
    foreach ($a in $anchors) { if ("$($a.Name)" -eq $targetFile) { $anchor = $a; break } }
    if ($null -eq $anchor) { return $null }
    $g = (Get-GridButtonsExact $buttonName).Grid
    if (Test-TwoColumnBand $anchors) {
        $midX = ($anchors[0].Cx + $anchors[1].Cx) / 2.0
        $picked = Pick-ColumnElem $g $anchor $midX
        if ($null -ne $picked) { return $picked.El }
        return $null
    }
    $idx = Get-RowDisplayIndex $targetFile
    if ($idx -lt 0 -or $idx -ge $g.Count) { return $null }
    return $g[$idx].El
}
function Get-EditValue($el) {
    if ($null -eq $el) { return $null }
    try { return "$($el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value)" } catch {}
    try { return "$($el.GetCurrentPattern([System.Windows.Automation.RangeValuePattern]::Pattern).Current.Value)" } catch { return $null }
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
function Type-SlowChars([string]$text) {
    foreach ($ch in $text.ToCharArray()) {
        [System.Windows.Forms.SendKeys]::SendWait([string]$ch)
        Start-Sleep -Milliseconds 70
    }
    Start-Sleep -Milliseconds 400
}
function Clear-And-TypeInto($el, [string]$text) {
    $focused = Focus-EditEl $el
    [System.Windows.Forms.SendKeys]::SendWait('^a')
    Start-Sleep -Milliseconds 200
    [System.Windows.Forms.SendKeys]::SendWait('{DELETE}')
    Start-Sleep -Milliseconds 300
    Type-SlowChars $text
    $valNow = Get-EditValue $el
    $how = "focus=$focused cleared valAfterType=[$valNow]"
    if ($valNow -ne $null -and $valNow -ne $text) {
        [System.Windows.Forms.SendKeys]::SendWait('^a')
        Start-Sleep -Milliseconds 250
        Type-SlowChars $text
        $valNow = Get-EditValue $el
        $how += "+retyped(val=[$valNow])"
    }
    return $how
}
function Region-DiffPct([string]$pathA, [string]$pathB, $rect) {
    $bmpA = $null; $bmpB = $null
    try {
        $bmpA = [System.Drawing.Bitmap]::FromFile($pathA)
        $bmpB = [System.Drawing.Bitmap]::FromFile($pathB)
        $x0 = [Math]::Max(0, [int]$rect.X); $y0 = [Math]::Max(0, [int]$rect.Y)
        $x1 = [Math]::Min($bmpA.Width, [int]$rect.X + [int]$rect.W)
        $y1 = [Math]::Min($bmpA.Height, [int]$rect.Y + [int]$rect.H)
        if ($x1 -le $x0 -or $y1 -le $y0) { return -1.0 }
        $diff = 0; $total = 0
        for ($y = $y0; $y -lt $y1; $y += 3) {
            for ($x = $x0; $x -lt $x1; $x += 3) {
                $pa = $bmpA.GetPixel($x, $y); $pb = $bmpB.GetPixel($x, $y)
                $total += 1
                if (([Math]::Abs($pa.R - $pb.R) + [Math]::Abs($pa.G - $pb.G) + [Math]::Abs($pa.B - $pb.B)) -gt 24) { $diff += 1 }
            }
        }
        if ($total -eq 0) { return -1.0 }
        return [Math]::Round(100.0 * $diff / $total, 3)
    } catch {
        return -1.0
    } finally {
        if ($bmpA) { $bmpA.Dispose() }
        if ($bmpB) { $bmpB.Dispose() }
    }
}
function Test-DetailsRowsPresent {
    $names = Get-CurrentFileNames
    if ($names.Count -ne 2) { return $false }
    $anchors = @(Get-FileAnchorsGrid $names)
    if ($anchors.Count -ne 2) { return $false }
    $ren = (Get-GridEditsByName $RenameAria).Grid
    return ($ren.Count -ge 2)
}
function Wait-DetailsRows([int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { if (Test-DetailsRowsPresent) { return $true } } catch {}
        Start-Sleep -Milliseconds 500
    }
    return (Test-DetailsRowsPresent)
}
function Pick-RowElem($list, $ren, [int]$nextColX) {
    # Column-aware assignment for the fit snapshot: candidates in
    # this rename's column (X at/after the rename, before the next
    # column's rename X) at or below the rename top; pick the
    # topmost (each row contributes exactly one per element type).
    # (Plain (Y,X) index pairing misassigns across Details2
    # columns when the two columns' tops differ by a few px and
    # their content heights differ — run 1 lesson.)
    $cands = @()
    foreach ($o in @($list)) {
        if ($o.Cx -lt ($ren.X - 10)) { continue }
        if ($nextColX -ge 0 -and $o.Cx -ge $nextColX) { continue }
        if ($o.Y -lt ($ren.Y - 12)) { continue }
        $cands += $o
    }
    if ($cands.Count -eq 0) { return $null }
    return (@($cands | Sort-Object Y, X)[0])
}
function Get-GridImageRects {
    $out = @()
    foreach ($img in @(Get-TileImages)) {
        try { $out += Get-RectObj $img } catch {}
    }
    return @($out | Sort-Object Y, X)
}
function Get-FitData([string]$modeLabel, [int]$bandHCss) {
    # Per-row fit vs the per-mode fixed row band (fix wave;
    # $bandHCss synced with home.rs DETAILS_ROW_H/DETAILS2_ROW_H):
    # bandTop is wrapper-rect-derived from the row's thumbnail
    # IMAGE top (wrapper border+padding ~5 CSS px above it; row
    # wrappers are not UIA groups in the webview tree, so the
    # image rect is the wrapper anchor — the feasible proxy),
    # falling back to the rename edit when no image pairs. An
    # element whose rect bottom passes bandBottom is clipped by
    # the wrapper overflow:hidden. The rename edit exempts the
    # TOP check (it is the row's first element and cannot clip
    # upward in layout; run 2 showed its Details2 UIA rect can
    # be stale-shifted above the wrapper top — AX rect anomaly,
    # recorded in the row text when observed) — its bottom is
    # still checked like every other element.
    $scale = [double]$script:DpiScale
    $bandH = [int]($bandHCss * $scale)
    $parts = @()
    $allFit = $true
    $renG = (Get-GridEditsByName $RenameAria).Grid
    $yrG = (Get-GridEditsByName $YearAria).Grid
    $tgG = (Get-GridEditsByName $AddTagAria).Grid
    $ntG = (Get-GridEditsByName $NotesAria).Grid
    $imgs = @(Get-GridImageRects)
    $starVals = @('1.5','2.5','3.5','4.5','5.5')
    $renXs = @($renG | ForEach-Object { $_.X } | Sort-Object -Unique)
    $twoCol = ($renXs.Count -ge 2)
    $colMid = -1
    if ($twoCol) { $colMid = [int](($renXs[0] + $renXs[$renXs.Count - 1]) / 2) }
    for ($i = 0; $i -lt $renG.Count; $i++) {
        $img = $null
        if ($twoCol) {
            $side = ($renG[$i].Cx -lt $colMid)
            $imgCands = @($imgs | Where-Object { ($_.Cx -lt $colMid) -eq $side })
            if ($imgCands.Count -ge 1) { $img = @($imgCands | Sort-Object Y, X)[0] }
        } elseif ($i -lt $imgs.Count) {
            $img = $imgs[$i]
        }
        if ($null -ne $img) {
            $bandTop = [int]($img.Y - 5 * $scale)
            $bandSrc = "bandTopFromImgTop=$($img.Y)"
        } else {
            $bandTop = [int]($renG[$i].Y - 5 * $scale)
            $bandSrc = "bandTopFromRenameTop(no-img)"
        }
        $bandBot = $bandTop + $bandH
        $rowParts = @("row$i $modeLabel bandHCss=$bandHCss bandTop=$bandTop bandBot=$bandBot(scale=$scale) $bandSrc renameTop=$($renG[$i].Y)")
        if ($renG[$i].Y -lt ($bandTop - 3)) { $rowParts += "renameTopAnomaly=renameRectAboveWrapperTop(staleAXrect,suspect)" }
        $nextColX = -1
        foreach ($x in $renXs) { if ($x -gt ($renG[$i].X + 50)) { $nextColX = [int]$x; break } }
        $checks = @()
        $checks += @{ Label = 'rename'; O = $renG[$i] }
        $oYr = Pick-RowElem $yrG $renG[$i] $nextColX
        if ($null -ne $oYr) { $checks += @{ Label = 'year'; O = $oYr } }
        $oTg = Pick-RowElem $tgG $renG[$i] $nextColX
        if ($null -ne $oTg) { $checks += @{ Label = 'tagInput'; O = $oTg } }
        $oNt = Pick-RowElem $ntG $renG[$i] $nextColX
        if ($null -ne $oNt) { $checks += @{ Label = 'notes'; O = $oNt } }
        foreach ($v in $starVals) {
            $sg = (Get-GridButtonsExact "$StarWord $v").Grid
            $oSt = Pick-RowElem $sg $renG[$i] $nextColX
            if ($null -ne $oSt) { $checks += @{ Label = "star$v"; O = $oSt } }
        }
        foreach ($c in $checks) {
            $o = $c.O
            $bot = [int]($o.Y + $o.H)
            $margin = $bandBot - $bot
            $botOk = ($bot -le ($bandBot + 3))
            $topOk = ($o.Y -ge ($bandTop - 3))
            $fits = $botOk -and ($topOk -or $c.Label -eq 'rename')
            if (-not $fits) { $allFit = $false }
            $rowParts += "$($c.Label):y=$($o.Y) bot=$bot fits=$fits marginToBandBot=$margin"
        }
        $parts += ($rowParts -join ' ')
    }
    return @{ Text = ($parts -join ' | '); AllFit = $allFit }
}
function Move-MouseNeutral {
    # Fix wave: park over the details PANE (right edge, outside
    # the grid rows) — the old top-left park (Left+70, Top+66)
    # lands inside the first row's thumbnail when maximized,
    # hover-scrubbing that row's <img> out of the UIA image list
    # (broke probe (d) thumb targeting in fix-wave run 3).
    $wr = Get-WindowRectSafe
    [void][Win32T19]::SetCursorPos([int]($wr.Right - 90), [int]($wr.Top + 120))
    Start-Sleep -Milliseconds 700
}

$pass = $false
$corePass = $false
$gateInputDirs = 'FAIL-DEAD'
$gateSetupRename = 'FAIL-DEAD'
$gateDetailsToolbar = 'FAIL-DEAD'
$gateCtrl4 = 'FAIL-DEAD'
$gateRowStars = 'FAIL-DEAD'
$gateProbeA = 'FAIL-DEAD'
$gateCtrl5 = 'FAIL-DEAD'
$gateDetails2Cols = 'FAIL-DEAD'
$gateDetails2RightStar = 'FAIL-DEAD'
$gateDetails2RightYear = 'FAIL-DEAD'
$gateDblClickWord = 'FAIL-DEAD'
$gateBatchTagClick = 'FAIL-DEAD'
$gateThumbReturn = 'FAIL-DEAD'
$gatePaneYear = 'FAIL-DEAD'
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

    $spikeMp4s = Assert-SpikeListing 'before'
    $designated = @($spikeMp4s | Where-Object { $_.Name -like 'Jeremy Zucker*' })
    if ($designated.Count -ne 1) { throw "designated spike copy (Jeremy Zucker) not uniquely found: count=$($designated.Count)" }
    $fileA0 = $designated[0]
    $fileB0 = @($spikeMp4s | Where-Object { $_.FullName -ne $fileA0.FullName })[0]
    foreach ($m in $spikeMp4s) { $spikeShaBefore[$m.FullName] = (Get-FileHash $m.FullName -Algorithm SHA256).Hash }
    $note += "copyA=$($fileA0.FullName) size=$($fileA0.Length) sha=$($spikeShaBefore[$fileA0.FullName])"
    $note += "copyB=$($fileB0.FullName) size=$($fileB0.Length) sha=$($spikeShaBefore[$fileB0.FullName])"

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF...04B value BEFORE journey (asserted)" }
    if ($vcSettingsShaBefore -ne $KnownSettingsSha) { throw "guarded settings SHA differs from known 49386FF0...24F value BEFORE journey (asserted)" }

    if (Test-Path $SrcDir) { Remove-Item $SrcDir -Recurse -Force }
    New-Item -ItemType Directory -Path $SrcDir | Out-Null
    Copy-Item $fileA0.FullName (Join-Path $SrcDir $fileA0.Name)
    Copy-Item $fileB0.FullName (Join-Path $SrcDir $fileB0.Name)
    $srcListing = @(Get-ChildItem $SrcDir -File | ForEach-Object { "$($_.Name)($($_.Length))" })
    $note += "tempSrc=$SrcDir files=$($srcListing -join '|')"
    if (@(Get-ChildItem $SrcDir -File).Count -ne 2) { throw "temp source does not hold exactly 2 mp4 copies" }
    if (-not (Assert-SpikeShas 'after-copy' $spikeShaBefore)) { throw "spike mp4 SHA changed during temp copy (forbidden)" }
    Log-Step 'spike-layout' 'PASS' "temp source layout flat (both mp4 COPIES); spike originals untouched (listing 2 mp4s, SHAs unchanged)"

    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash) metaShowBitrate0=$(Get-SettingToggle $TestSettings 'metaShowBitrate') showVideoNotes0=$(Get-SettingToggle $TestSettings 'showVideoNotes') manualTags0=$(Get-SettingToggle $TestSettings 'manualTags')"
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutFresh=$HubOut hubPath=$HubPath"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch: wizard import =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task19-00-launch.png')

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
    [void][Win32T19]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task19-01-wizard-filled.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $grid2 = $null
    for ($i = 0; $i -lt 240 -and $null -eq $grid2; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $grid2 = Test-TextPresent (Get-Root) $NeedleGrid2 } catch {}
    }
    $note += "gridAfterWizard=[$grid2]"
    if ($null -eq $grid2) { throw "grid with 2 items never appeared after wizard import" }
    $hubOkPoll = Poll-FileCond 120 {
        try {
            $j = Get-Content $HubPath -Raw -Encoding UTF8 | ConvertFrom-Json
            return (@($j.images).Count -eq 2)
        } catch { return $false }
    }
    $note += "diskHubImages2Poll=$hubOkPoll"
    if (-not $hubOkPoll) { throw "copy hub on disk does not hold 2 images after wizard import" }
    Save-FullScreenshot (Shot 'task19-02-grid2-after-wizard.png')
    $hubNow = (Read-JsonRetry $HubPath 20).Json
    if ($null -eq $hubNow) { throw "copy hub .vha2 not readable after wizard import" }
    $imgs = @($hubNow.images)
    $imgDesc = @($imgs | ForEach-Object { "file=$($_.fileName) hash=$($_.hash) clean=[$($_.cleanName)] screens=$($_.screens) starsState=$(Get-DiskFieldState "$($_.hash)" 'stars') yearState=$(Get-DiskFieldState "$($_.hash)" 'year') tagsState=$(Get-DiskTagsStr "$($_.hash)")" })
    $note += "diskImages=[$($imgDesc -join '; ')]"
    $dirProps = @($hubNow.inputDirs.PSObject.Properties)
    $p0 = if ($dirProps.Count -ge 1) { "$($dirProps[0].Value.path)" } else { '' }
    $inputDirsOk = ($dirProps.Count -eq 1) -and ($p0.TrimEnd('\') -eq $SrcDir.TrimEnd('\'))
    $gateInputDirs = if ($inputDirsOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'hub-inputdirs-exact' $gateInputDirs "copy hub inputDirs count=$($dirProps.Count) path0=[$p0] expectedExact=[$SrcDir] (wizard-created hub; asserted post-create before any rename leg so renames can only hit temp copies)"
    if (-not $inputDirsOk) { throw "inputDirs assertion failed — refusing to run rename legs against an unexpected source dir" }
    Log-Step 'wizard-import' 'PASS' "2 videos imported from flat temp source layout"
    $imgA = @($imgs | Where-Object { "$($_.fileName)" -like 'Jeremy Zucker*' })[0]
    $imgB = @($imgs | Where-Object { "$($_.fileName)" -notlike 'Jeremy Zucker*' })[0]
    if ($null -eq $imgA -or $null -eq $imgB) { throw "disk hub does not carry both expected images" }
    $script:HashA = "$($imgA.hash)"
    $script:HashB = "$($imgB.hash)"
    $hA = $script:HashA; $hB = $script:HashB
    $note += "hashA=$hA hashB=$hB fileA=$($imgA.fileName) fileB=$($imgB.fileName) screensA=$($imgA.screens) screensB=$($imgB.screens)"

    # ================= SETUP: pane rename A -> RenamedDetails =================
    # (Thumbnail mode: exactly one rename edit exists, the pane's.
    # This gives probe (d) a SHORT collision target; it also
    # exercises the extracted MetaEditor in the pane.)
    $selSetup = Select-ItemByDiskImage $imgA 'A-setup-rename'
    $note += "setupSelect=$selSetup"
    $renSnap0 = Get-GridEditsByName $RenameAria
    $paneRen0 = if ($renSnap0.Pane.Count -ge 1) { $renSnap0.Pane[0].El } else { $null }
    if ($null -eq $paneRen0) { throw "setup: pane rename edit not found (grid=$($renSnap0.Grid.Count) pane=$($renSnap0.Pane.Count))" }
    $oldPathA = Join-Path $SrcDir "$($imgA.fileName)"
    $oldShaA = if (Test-Path $oldPathA) { (Get-FileHash $oldPathA -Algorithm SHA256).Hash } else { 'missing-before' }
    $renTypeHow = 'never'
    for ($rt = 1; $rt -le 3; $rt++) {
        $renSnapT = Get-GridEditsByName $RenameAria
        if ($renSnapT.Pane.Count -lt 1) { $renTypeHow = "try$rt pane-rename-gone"; break }
        $renTypeHow = "try$rt " + (Clear-And-TypeInto $renSnapT.Pane[0].El $NewCleanName)
        $vNow = Get-EditValue (Get-GridEditsByName $RenameAria).Pane[0].El
        $renTypeHow += " verify=[$vNow]"
        if ($vNow -eq $NewCleanName) { break }
        Start-Sleep -Milliseconds 700
    }
    $note += "setupRenameType=$renTypeHow oldShaA=$oldShaA"
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 800
    $setupRenOk = Poll-FileCond 30 {
        $im2 = Get-DiskImageByHash $hA
        return ($null -ne $im2 -and "$($im2.fileName)" -eq "$NewCleanName.mp4" -and "$($im2.cleanName)" -eq $NewCleanName)
    }
    $newPathA = Join-Path $SrcDir "$NewCleanName.mp4"
    $setupSrcOk = (Test-Path $newPathA) -and (-not (Test-Path $oldPathA))
    $newShaA = if (Test-Path $newPathA) { (Get-FileHash $newPathA -Algorithm SHA256).Hash } else { 'missing' }
    $note += "setupRename pollOk=$setupRenOk srcOk=$setupSrcOk newShaUnchanged=$(($newShaA -eq $oldShaA)) diskA=$(Get-DiskFieldState $hA 'fileName')"
    try { Save-FullScreenshot (Shot 'task19-03-setup-pane-rename.png') } catch {}
    $gateSetupRename = if ($setupRenOk -and $setupSrcOk -and ($newShaA -eq $oldShaA)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'setup-pane-rename-target' $gateSetupRename "SETUP (collision target for probe d): pane rename A ($selSetup) typed [$NewCleanName] ($renTypeHow) + Enter; disk fileName=$(Get-DiskFieldState $hA 'fileName') pollOk=$setupRenOk; temp src: old gone=$(-not (Test-Path $oldPathA)) new present=$(Test-Path $newPathA) contentShaUnchanged=$(($newShaA -eq $oldShaA)) (screenshot task19-03-setup-pane-rename.png)"
    if ($gateSetupRename -ne 'PASS') { throw "setup pane rename failed — probe (d) collision target not established" }

    # ================= SETUP: showVideoNotes ON =================
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked (notes setup)" }
    $cbReady = Poll-FileCond 30 { $null -ne (Find-CheckBoxByAria (Get-Root) 'showVideoNotes') }
    $note += "settingsShowVideoNotesReady=$cbReady"
    if (-not $cbReady) { $null = Dump-UIA 'settings-no-showVideoNotes'; throw "showVideoNotes checkbox not found on Settings screen" }
    $svnPre = Get-CheckBoxToggleState (Find-CheckBoxByAria (Get-Root) 'showVideoNotes')
    $svnHow = Toggle-CheckboxToState 'showVideoNotes' $true
    $svnDisk = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'showVideoNotes') -eq $true }
    $note += "showVideoNotesSetup pre=$svnPre how=$svnHow diskOn=$svnDisk"
    try { Save-FullScreenshot (Shot 'task19-04-settings-notes-on.png') } catch {}
    if (-not $svnDisk) { throw "showVideoNotes ON did not persist to settings COPY (setup for fit probe)" }
    $homeBack1 = Return-Home-FromSettings 2
    $note += "returnHomeAfterNotesSetup=$homeBack1"
    Log-Step 'setup-notes-on-enter-details' 'PASS' "showVideoNotes ON persisted to settings COPY; back Home grid=2"

    # ================= Details via TOOLBAR =================
    Move-MouseNeutral
    $invD = Invoke-ButtonExact $BtnDetails
    $note += "toolbarDetailsInvoke=$invD"
    $detOk = Wait-DetailsRows 25
    Start-Sleep -Milliseconds 1500
    Move-MouseNeutral
    Start-Sleep -Milliseconds 600
    $snapD = Describe-RowSnapshot
    $imgCountD = @(Get-TileImages).Count
    $note += "detailsAfterToolbar ok=$detOk $snapD gridTileImages=$imgCountD"
    try { Save-FullScreenshot (Shot 'task19-05-details-toolbar.png') } catch {}
    $null = Dump-UIA 'details-toolbar'
    $renGridD = (Get-GridEditsByName $RenameAria).Grid.Count
    $yrGridD = (Get-GridEditsByName $YearAria).Grid.Count
    $tgGridD = (Get-GridEditsByName $AddTagAria).Grid.Count
    $gateDetailsToolbar = if ($detOk -and $imgCountD -ge 2 -and $renGridD -ge 2 -and $yrGridD -ge 2 -and $tgGridD -ge 2) { 'PASS' } else { 'FAIL' }
    Log-Gate 'details-toolbar-rows' $gateDetailsToolbar "toolbar exact button [$BtnDetails] invoke=$invD; rows present=$detOk ($snapD); grid tile images=$imgCountD (required >=2, thumb block per row); grid edits rename=$renGridD year=$yrGridD tag=$tgGridD (required >=2 each, row MetaEditors); mouse parked neutral before snapshot (no hover scrub) (screenshot task19-05-details-toolbar.png, dump-details-toolbar.txt)"
    if (-not $detOk) { throw "Details rows never appeared after toolbar activation" }

    # ================= Ctrl+4 dispatch =================
    $invThumb1 = Invoke-ButtonExact $BtnThumb
    Start-Sleep -Milliseconds 1200
    $backTh1 = Wait-GridTotal 2 20
    $note += "preCtrl4 toolbarThumb invoke=$invThumb1 gridBack=$backTh1 total=$(Get-GridTotalNow)"
    $imgANow0 = Get-DiskImageByHash $hA
    $selCtrl4 = Select-ItemByDiskImage $imgANow0 'A-pre-ctrl4'
    $note += "preCtrl4Select=$selCtrl4"
    Chord-Press 0x34
    $ctrl4Ok = Wait-DetailsRows 15
    $ctrl4How = "chord1 ok=$ctrl4Ok"
    if (-not $ctrl4Ok) {
        $imgANow0b = Get-DiskImageByHash $hA
        try { $selCtrl4b = Select-ItemByDiskImage $imgANow0b 'A-pre-ctrl4-retry'; $ctrl4How += " reselect=($selCtrl4b)" } catch { $ctrl4How += " reselect-failed=$_" }
        Chord-Press 0x34
        $ctrl4Ok = Wait-DetailsRows 15
        $ctrl4How += " chord2 ok=$ctrl4Ok"
    }
    $note += "ctrl4 $ctrl4How snapshot=$(Describe-RowSnapshot)"
    try { Save-FullScreenshot (Shot 'task19-06-details-ctrl4.png') } catch {}
    $gateCtrl4 = if ($ctrl4Ok) { 'PASS' } else { 'FAIL' }
    Log-Gate 'details-ctrl4-dispatch' $gateCtrl4 "back to Thumbnail via toolbar (invoke=$invThumb1 gridBack=$backTh1), tile click select A ($selCtrl4), Ctrl+4 via keybd_event(0x34): $ctrl4How (screenshot task19-06-details-ctrl4.png)"
    if (-not $ctrl4Ok) {
        $note += "ctrl4 FAILED, falling back to toolbar Details for the remaining legs (recorded honestly)"
        $invD2 = Invoke-ButtonExact $BtnDetails
        $fb = Wait-DetailsRows 20
        $note += "ctrl4Fallback toolbarInvoke=$invD2 rowsOk=$fb"
        if (-not $fb) { throw "Details rows unavailable after Ctrl+4 failure and toolbar fallback" }
    }

    # ================= Probe (c): scrub over EDITOR half =================
    $probeCDetail = ''
    $gateProbeC = 'FAIL-DEAD'
    try {
        $imgAC = Get-DiskImageByHash $hA
        $fileAC = "$($imgAC.fileName)"
        $visC = Ensure-AnchorVisible $fileAC
        Move-MouseNeutral
        Start-Sleep -Milliseconds 700
        $anchorsC = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
        $idxC = Get-RowDisplayIndex $fileAC
        $imgsBeforeC = @(Get-TileImages)
        $imgRectC = $null
        if ($idxC -ge 0 -and $idxC -lt $imgsBeforeC.Count) {
            $rC = $imgsBeforeC[$idxC].Current.BoundingRectangle
            $imgRectC = @{ X = [int]$rC.X; Y = [int]$rC.Y; W = [int]$rC.Width; H = [int]$rC.Height }
        }
        $shotCBefore = Shot 'task19-07-probeC-before-hover.png'
        try { Save-FullScreenshot $shotCBefore } catch {}
        $anchorC = if ($idxC -ge 0 -and $idxC -lt $anchorsC.Count) { $anchorsC[$idxC] } else { $null }
        if ($null -eq $anchorC) { throw "probeC anchor missing" }
        # Hover point: editor half of row A, to the RIGHT of the
        # fileName anchor text (inside the editor, clear of inputs).
        $hoverX = [int]($anchorC.Cx + 130 * [double]$script:DpiScale)
        $hoverY = [int]$anchorC.Cy
        Ensure-Foreground
        [void][Win32T19]::SetCursorPos($hoverX, $hoverY)
        Start-Sleep -Milliseconds 1500
        $imgsAfterC = @(Get-TileImages)
        $shotCAfter = Shot 'task19-08-probeC-hover-editor-half.png'
        try { Save-FullScreenshot $shotCAfter } catch {}
        $pixC = -1.0
        if ($null -ne $imgRectC) { $pixC = Region-DiffPct $shotCBefore $shotCAfter $imgRectC }
        $renAfterC = (Get-GridEditsByName $RenameAria).Grid.Count
        $probeCDetail = "ensureAnchor=($visC); hover=($hoverX,$hoverY) anchorCxCy=$($anchorC.Cx),$($anchorC.Cy) file=[$fileAC]; gridImages before=$($imgsBeforeC.Count) afterHoverEditor=$($imgsAfterC.Count) (hovered row's <img> replaced by filmstrip scrub div when count drops); waited imgRect=$(if ($null -ne $imgRectC) { "$($imgRectC.X),$($imgRectC.Y) $($imgRectC.W)x$($imgRectC.H)" } else { 'none' }) tileRegionPixDiffPct=$pixC; renameGridAfter=$renAfterC"
        # PASS for this probe = the hover actually engaged the
        # tile scrub swap (img count drops) while over the editor.
        $gateProbeC = if ($imgsAfterC.Count -lt $imgsBeforeC.Count) { 'PASS' } else { 'FAIL' }
        Move-MouseNeutral
        Start-Sleep -Milliseconds 900
        $imgsBackC = @(Get-TileImages).Count
        $probeCDetail += "; after mouse-park gridImages=$imgsBackC"
        $note += "probeC $probeCDetail"
    } catch {
        $probeCDetail = "exception: $_"
        $gateProbeC = 'FAIL'
        $note += "probeC exception: $_"
        try { Move-MouseNeutral } catch {}
    }
    Log-Obs 'probe-c-scrub-over-editor' $gateProbeC "hovered EDITOR half of row A without clicking; observed tile state: $probeCDetail (screenshots task19-07/08; Task 2 concern: wrapper onmousemove x/TILE_W clamps to 1.0 over the editor half, so the swap shows the last filmstrip frame — recorded as observed, cosmetic)"

    # ================= Probe (b) fit, Details half (snapshot now, logged after Details2) =================
    try {
        $imgAB = Get-DiskImageByHash $hA
        $visB = Ensure-AnchorVisible "$($imgAB.fileName)"
        $fit1 = Get-FitData 'Details' $DetailsRowH
        $script:FitDetails = $fit1.Text
        $script:FitDetailsOk = [bool]$fit1.AllFit
        $note += "probeB-fit-details ensure=($visB) allFit=$($script:FitDetailsOk) $($script:FitDetails)"
    } catch {
        $script:FitDetails = "exception: $_"
        $script:FitDetailsOk = $false
        $note += "probeB-fit-details exception: $_"
    }

    # ================= ROW stars (disk) =================
    $imgAS = Get-DiskImageByHash $hA
    $fileAS = "$($imgAS.fileName)"
    $visS = Ensure-AnchorVisible $fileAS
    $preStarsA = Get-DiskFieldState $hA 'stars'
    $preStarsB = Get-DiskFieldState $hB 'stars'
    $starBtnName = "$StarWord 4.5"
    $starHow = 'never'
    $starOk = $false
    for ($stTry = 1; $stTry -le 3 -and -not $starOk; $stTry++) {
        $starEl = Find-RowStarEl $starBtnName $fileAS
        if ($null -eq $starEl) { $starHow = "try$stTry row-star-button-notfound snapshot=$(Describe-RowSnapshot)"; Start-Sleep -Milliseconds 800; continue }
        $idxS = Get-RowDisplayIndex $fileAS
        $cS = Element-Center $starEl
        $null = Scroll-IntoView $starEl
        Start-Sleep -Milliseconds 400
        $starEl = Find-RowStarEl $starBtnName $fileAS
        if ($null -eq $starEl) { $starHow = "try$stTry row-star-gone-after-scroll"; continue }
        $cS = Element-Center $starEl
        $clickHowS = Click-ElementCenter $starEl
        $starHow = "try$stTry displayIdx=$idxS $clickHowS at=$($cS.X),$($cS.Y)"
        $starOk = Poll-FileCond 12 {
            $im2 = Get-DiskImageByHash $hA
            return ($null -ne $im2 -and $null -ne $im2.PSObject.Properties['stars'] -and [double]$im2.stars -eq 4.5)
        }
        $starHow += " pollDisk45=$starOk"
        Start-Sleep -Milliseconds 500
    }
    $note += "rowStars ensure=($visS) preA=$preStarsA preB=$preStarsB how=$starHow diskA=$(Get-DiskFieldState $hA 'stars') diskB=$(Get-DiskFieldState $hB 'stars')"
    try { Save-FullScreenshot (Shot 'task19-09-row-stars-after.png') } catch {}
    $gateRowStars = if ($starOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'row-editor-stars-disk' $gateRowStars "in Details, clicked ROW editor (not pane) '$starBtnName' for A file=[$fileAS] ($starHow; ensureAnchor=$visS); disk re-read by hash A stars=$(Get-DiskFieldState $hA 'stars') pollOk=$starOk (B stars=$(Get-DiskFieldState $hB 'stars'), pre A=$preStarsA B=$preStarsB) (screenshot task19-09-row-stars-after.png)"

    # ================= Probe (a): row-to-row tag draft displacement =================
    $probeADetail = ''
    $gateProbeA = 'FAIL-DEAD'
    $preTagsA = Get-DiskTagsStr $hA
    $preTagsB = Get-DiskTagsStr $hB
    try {
        $imgAA = Get-DiskImageByHash $hA
        $imgAB2 = Get-DiskImageByHash $hB
        $fileAA = "$($imgAA.fileName)"; $fileAB = "$($imgAB2.fileName)"
        $visA1 = Ensure-AnchorVisible $fileAA
        Move-MouseNeutral
        Start-Sleep -Milliseconds 500
        # --- type draft in row A tag input WITHOUT Enter ---
        $tagAEl = Find-RowEditEl $AddTagAria $fileAA
        if ($null -eq $tagAEl) { throw "probeA row A tag input not found for file=[$fileAA] snapshot=$(Describe-RowSnapshot)" }
        $clickAHow = Click-ElementCenter $tagAEl
        Start-Sleep -Milliseconds 500
        $focusedA = $false
        try { $focusedA = $tagAEl.Current.HasKeyboardFocus } catch {}
        if (-not $focusedA) {
            $tagAEl2 = Find-RowEditEl $AddTagAria $fileAA
            $focusedA = Focus-EditEl $tagAEl2
            $clickAHow += "+setfocus=$focusedA"
            $tagAEl = $tagAEl2
        }
        [System.Windows.Forms.SendKeys]::SendWait('^a')
        Start-Sleep -Milliseconds 150
        [System.Windows.Forms.SendKeys]::SendWait('{DELETE}')
        Start-Sleep -Milliseconds 250
        Type-SlowChars $DraftTagA
        $tagAElAfter = Find-RowEditEl $AddTagAria $fileAA
        $valAFirst = Get-EditValue $tagAElAfter
        if ($valAFirst -ne $DraftTagA) {
            [System.Windows.Forms.SendKeys]::SendWait('^a')
            Start-Sleep -Milliseconds 200
            Type-SlowChars $DraftTagA
            $tagAElAfter = Find-RowEditEl $AddTagAria $fileAA
            $valAFirst = Get-EditValue $tagAElAfter
        }
        $tagBElPre = Find-RowEditEl $AddTagAria $fileAB
        $valBBeforeInteract = Get-EditValue $tagBElPre
        $note += "probeA draftA typed click=$clickAHow valA=[$valAFirst] valBbeforeInteract=[$valBBeforeInteract] preTagsA=$preTagsA preTagsB=$preTagsB"
        try { Save-FullScreenshot (Shot 'task19-10-probeA-draft-in-rowA.png') } catch {}
        # --- interact with row B tag input (click + type, still no Enter) ---
        $visA2 = Ensure-AnchorVisible $fileAB
        $tagBEl = Find-RowEditEl $AddTagAria $fileAB
        if ($null -eq $tagBEl) { throw "probeA row B tag input not found for file=[$fileAB] snapshot=$(Describe-RowSnapshot)" }
        $clickBHow = Click-ElementCenter $tagBEl
        Start-Sleep -Milliseconds 500
        $focusedB = $false
        try { $focusedB = [bool]$tagBEl.Current.HasKeyboardFocus } catch {}
        if (-not $focusedB) {
            $tagBEl2 = Find-RowEditEl $AddTagAria $fileAB
            $focusedB = Focus-EditEl $tagBEl2
            $clickBHow += "+setfocus=$focusedB"
            $tagBEl = $tagBEl2
        }
        $valBAfterClick = Get-EditValue (Find-RowEditEl $AddTagAria $fileAB)
        [System.Windows.Forms.SendKeys]::SendWait('^a')
        Start-Sleep -Milliseconds 150
        [System.Windows.Forms.SendKeys]::SendWait('{DELETE}')
        Start-Sleep -Milliseconds 250
        Type-SlowChars $TagB
        $valBTyped = Get-EditValue (Find-RowEditEl $AddTagAria $fileAB)
        $valAAfterB = Get-EditValue (Find-RowEditEl $AddTagAria $fileAA)
        if ($valBTyped -ne $TagB) {
            [System.Windows.Forms.SendKeys]::SendWait('^a')
            Start-Sleep -Milliseconds 200
            Type-SlowChars $TagB
            $valBTyped = Get-EditValue (Find-RowEditEl $AddTagAria $fileAB)
            $valAAfterB = Get-EditValue (Find-RowEditEl $AddTagAria $fileAA)
        }
        $note += "probeA interactB click=$clickBHow valBAfterClick=[$valBAfterClick] valBTyped=[$valBTyped] valAAfterBType=[$valAAfterB]"
        try { Save-FullScreenshot (Shot 'task19-11-probeA-displaced-B-typed.png') } catch {}
        # --- submit B with Enter ---
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 800
        $bPoll = Poll-FileCond 25 { Disk-TagsContain $hB $TagB }
        $diskTagsA = Get-DiskTagsStr $hA
        $diskTagsB = Get-DiskTagsStr $hB
        $aHasDraft = Disk-TagsContain $hA $DraftTagA
        $aHasTagB = Disk-TagsContain $hA $TagB
        $bHasDraft = Disk-TagsContain $hB $DraftTagA
        $probeADetail = "preTags A=[$preTagsA] B=[$preTagsB]; draftA=[$DraftTagA] typed in row A (clickA=$clickAHow) valA=[$valAFirst] (no Enter); valBbeforeInteract=[$valBBeforeInteract]; interact row B (clickB=$clickBHow, ensureAnchorB=$visA2) valBAfterClick=[$valBAfterClick]; typed tagB=[$TagB] valBTyped=[$valBTyped]; valAAfterBType=[$valAAfterB] (displacement REQUIRED by predicate: valAAfterB must be exactly empty after B typing, single-slot WIP replaced); Enter submit on B pollOk=$bPoll; diskTagsAfter A=[$diskTagsA] B=[$diskTagsB]; wrongCommitChecks aHasDraft=$aHasDraft aHasTagB=$aHasTagB bHasDraft=$bHasDraft (all must be False, B must gain only its submitted tag)"
        # Fix wave: displacement is ENCODED in the predicate —
        # after typing in row B, row A's input must read exactly
        # empty (single-slot WIP replaced), not merely "recorded".
        $gateProbeA = if ($bPoll -and ($valAAfterB -eq "") -and -not $aHasDraft -and -not $aHasTagB -and -not $bHasDraft) { 'PASS' } else { 'FAIL' }
        try { Save-FullScreenshot (Shot 'task19-12-probeA-submitted-B.png') } catch {}
    } catch {
        $probeADetail = "exception after preTags A=[$preTagsA] B=[$preTagsB]: $_"
        $gateProbeA = 'FAIL'
        $note += "probeA exception: $_"
    }
    Log-Gate 'probe-a-row-to-row-tags' $gateProbeA $probeADetail

    # ================= Ctrl+5 + Details2 two columns =================
    Chord-Press 0x35
    Start-Sleep -Milliseconds 1200
    $ctrl5Ok = $false
    $ctrl5How = 'chord1'
    for ($c5 = 0; $c5 -lt 16 -and -not $ctrl5Ok; $c5++) {
        try {
            $anchors5 = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
            if ($anchors5.Count -eq 2 -and [Math]::Abs($anchors5[0].Y - $anchors5[1].Y) -le 25 * [double]$script:DpiScale -and [Math]::Abs($anchors5[0].X - $anchors5[1].X) -ge 150 * [double]$script:DpiScale) { $ctrl5Ok = $true }
        } catch {}
        if (-not $ctrl5Ok) { Start-Sleep -Milliseconds 600 }
    }
    $ctrl5How += " ok=$ctrl5Ok"
    if (-not $ctrl5Ok) {
        $ctrl5How += ' retry-chord'
        Chord-Press 0x35
        for ($c5b = 0; $c5b -lt 16 -and -not $ctrl5Ok; $c5b++) {
            try {
                $anchors5 = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
                if ($anchors5.Count -eq 2 -and [Math]::Abs($anchors5[0].Y - $anchors5[1].Y) -le 25 * [double]$script:DpiScale -and [Math]::Abs($anchors5[0].X - $anchors5[1].X) -ge 150 * [double]$script:DpiScale) { $ctrl5Ok = $true }
            } catch {}
            if (-not $ctrl5Ok) { Start-Sleep -Milliseconds 600 }
        }
        $ctrl5How += " ok2=$ctrl5Ok"
    }
    $note += "ctrl5 $ctrl5How snapshot=$(Describe-RowSnapshot)"
    try { Save-FullScreenshot (Shot 'task19-13-details2-ctrl5.png') } catch {}
    $gateCtrl5 = if ($ctrl5Ok) { 'PASS' } else { 'FAIL' }
    Log-Gate 'details2-ctrl5-dispatch' $gateCtrl5 "from Details, Ctrl+5 via keybd_event(0x35): $ctrl5How; two-column anchor band check (same Y band, X separated) passed=$ctrl5Ok (screenshot task19-13-details2-ctrl5.png)"
    if (-not $ctrl5Ok) {
        $note += "ctrl5 FAILED, falling back to toolbar Details2 (recorded honestly)"
        $invD22 = Invoke-ButtonExact $BtnDetails2
        Start-Sleep -Milliseconds 1500
        $note += "ctrl5Fallback toolbarInvoke=$invD22 snapshot=$(Describe-RowSnapshot)"
        try { Save-FullScreenshot (Shot 'task19-13b-details2-toolbar-fallback.png') } catch {}
    }
    Move-MouseNeutral
    Start-Sleep -Milliseconds 800
    $anchorsD2 = @(Get-FileAnchorsGrid (Get-CurrentFileNames))
    $renD2 = (Get-GridEditsByName $RenameAria).Grid
    $d2Detail = "anchors=$($anchorsD2.Count) snapshot=$(Describe-RowSnapshot)"
    if ($anchorsD2.Count -eq 2) {
        $dy2 = [Math]::Abs($anchorsD2[0].Y - $anchorsD2[1].Y)
        $dx2 = [Math]::Abs($anchorsD2[0].X - $anchorsD2[1].X)
        $d2Detail += " anchor0=[$($anchorsD2[0].Name)]@($($anchorsD2[0].X),$($anchorsD2[0].Y)) anchor1=[$($anchorsD2[1].Name)]@($($anchorsD2[1].X),$($anchorsD2[1].Y)) dy=$dy2 dx=$dx2 scale=$($script:DpiScale) sameBandTol=$([int](25 * [double]$script:DpiScale))"
    }
    if ($renD2.Count -eq 2) {
        $rdy = [Math]::Abs($renD2[0].Y - $renD2[1].Y)
        $rdx = [Math]::Abs($renD2[0].X - $renD2[1].X)
        $d2Detail += " rename0@($($renD2[0].X),$($renD2[0].Y)) rename1@($($renD2[1].X),$($renD2[1].Y)) renameDy=$rdy renameDx=$rdx"
    }
    # Fix-wave offset investigation evidence: thumbnail image tops
    # (wrapper-aligned anchors) vs rename-edit tops. Run 2 showed
    # image tops aligned (dy~1px) while rename tops differed by
    # 29px with the right column's rename rect ABOVE its own
    # thumbnail top (impossible in layout) => stale WebView AX
    # rects, not a grid offset. Record both dy values each run.
    $imgsD2 = @(Get-TileImages)
    if ($imgsD2.Count -eq 2) {
        $ir0 = $imgsD2[0].Current.BoundingRectangle; $ir1 = $imgsD2[1].Current.BoundingRectangle
        $d2Detail += " imgTop0=$([int]$ir0.Y) imgTop1=$([int]$ir1.Y) imgDy=$([Math]::Abs([int]$ir0.Y - [int]$ir1.Y))"
    }
    $null = Dump-UIA 'details2'
    try { Save-FullScreenshot (Shot 'task19-14-details2-geometry.png') } catch {}
    $gateDetails2Cols = 'FAIL'
    if ($anchorsD2.Count -eq 2 -and $renD2.Count -eq 2) {
        $dy2 = [Math]::Abs($anchorsD2[0].Y - $anchorsD2[1].Y)
        $dx2 = [Math]::Abs($anchorsD2[0].X - $anchorsD2[1].X)
        $rdy = [Math]::Abs($renD2[0].Y - $renD2[1].Y)
        if ($dy2 -le 25 * [double]$script:DpiScale -and $dx2 -ge 150 * [double]$script:DpiScale -and $rdy -le 25 * [double]$script:DpiScale) { $gateDetails2Cols = 'PASS' }
    }
    Log-Gate 'details2-two-columns' $gateDetails2Cols "Details2 geometry via UIA rects (both items same row band): $d2Detail (screenshots task19-13/14, dump-details2.txt)"

    # ================= Details2 RIGHT-column operability (core gates) =================
    # B sits in the right (half-width, long-path) column. Its ROW
    # editor star + year must be reachable and persist by hash,
    # with A unchanged. Real mouse/keyboard at rect centers is
    # the ground truth behind probe (b)'s rect-based fit verdict.
    $imgBR = Get-DiskImageByHash $hB
    $fileBR = "$($imgBR.fileName)"
    $visR = Ensure-AnchorVisible $fileBR
    $preStarBR = Get-DiskFieldState $hB 'stars'
    $preStarAR = Get-DiskFieldState $hA 'stars'
    $rightStarHow = 'never'
    $rightStarOk = $false
    $star3Btn = "$StarWord 3.5"
    for ($rsTry = 1; $rsTry -le 3 -and -not $rightStarOk; $rsTry++) {
        $starElR = Find-RowStarEl $star3Btn $fileBR
        if ($null -eq $starElR) { $rightStarHow = "try$rsTry rightcol-star-notfound snapshot=$(Describe-RowSnapshot)"; Start-Sleep -Milliseconds 800; continue }
        $null = Scroll-IntoView $starElR
        Start-Sleep -Milliseconds 400
        $starElR = Find-RowStarEl $star3Btn $fileBR
        if ($null -eq $starElR) { $rightStarHow = "try$rsTry rightcol-star-gone-after-scroll"; continue }
        $cR = Element-Center $starElR
        $clickHowR = Click-ElementCenter $starElR
        $rightStarHow = "try$rsTry $clickHowR at=$($cR.X),$($cR.Y)"
        $rightStarOk = Poll-FileCond 12 {
            $im2 = Get-DiskImageByHash $hB
            return ($null -ne $im2 -and $null -ne $im2.PSObject.Properties['stars'] -and [double]$im2.stars -eq 3.5)
        }
        $rightStarHow += " pollDiskB35=$rightStarOk"
        Start-Sleep -Milliseconds 500
    }
    $aStarAfterR = Get-DiskFieldState $hA 'stars'
    $aStarUnchangedR = ($aStarAfterR -eq $preStarAR)
    $note += "d2RightStar ensure=($visR) preB=$preStarBR preA=$preStarAR how=$rightStarHow diskB=$(Get-DiskFieldState $hB 'stars') diskA=$aStarAfterR aUnchanged=$aStarUnchangedR"
    try { Save-FullScreenshot (Shot 'task19-14b-details2-right-star.png') } catch {}
    $gateDetails2RightStar = if ($rightStarOk -and $aStarUnchangedR) { 'PASS' } else { 'FAIL' }
    Log-Gate 'details2-right-star-disk' $gateDetails2RightStar "in Details2 RIGHT column, clicked ROW editor (not pane) '$star3Btn' for B file=[$fileBR] ($rightStarHow; ensureAnchor=$visR); disk re-read by hash B stars=$(Get-DiskFieldState $hB 'stars') pollOk=$rightStarOk; A stars unchanged: pre=$preStarAR now=$aStarAfterR unchanged=$aStarUnchangedR (screenshot task19-14b-details2-right-star.png)"
    $preYearBR = Get-DiskFieldState $hB 'year'
    $preYearAR = Get-DiskFieldState $hA 'year'
    $rightYearHow = 'never'
    $rightYearOk = $false
    $RightYearVal = '1999'
    for ($ryTry = 1; $ryTry -le 3 -and -not $rightYearOk; $ryTry++) {
        $yrElR = Find-RowEditEl $YearAria $fileBR
        if ($null -eq $yrElR) { $rightYearHow = "try$ryTry rightcol-year-notfound snapshot=$(Describe-RowSnapshot)"; Start-Sleep -Milliseconds 800; continue }
        $rightYearHow = "try$ryTry " + (Clear-And-TypeInto $yrElR $RightYearVal)
        $vRy = Get-EditValue (Find-RowEditEl $YearAria $fileBR)
        $rightYearHow += " verify=[$vRy]"
        if ($vRy -ne $RightYearVal) { Start-Sleep -Milliseconds 700; continue }
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 600
        $rightYearOk = Poll-FileCond 20 {
            $im2 = Get-DiskImageByHash $hB
            return ($null -ne $im2 -and $null -ne $im2.PSObject.Properties['year'] -and "$($im2.year)" -eq $RightYearVal)
        }
        $rightYearHow += " diskPoll=$rightYearOk"
    }
    $aYearAfterR = Get-DiskFieldState $hA 'year'
    $aYearUnchangedR = ($aYearAfterR -eq $preYearAR)
    $note += "d2RightYear ensure=($visR) preB=$preYearBR preA=$preYearAR how=$rightYearHow diskB=$(Get-DiskFieldState $hB 'year') diskA=$aYearAfterR aUnchanged=$aYearUnchangedR"
    try { Save-FullScreenshot (Shot 'task19-14c-details2-right-year.png') } catch {}
    $gateDetails2RightYear = if ($rightYearOk -and $aYearUnchangedR) { 'PASS' } else { 'FAIL' }
    Log-Gate 'details2-right-year-disk' $gateDetails2RightYear "in Details2 RIGHT column, typed [$RightYearVal] into B's ROW year editor ($rightYearHow; ensureAnchor=$visR) + Enter; disk re-read by hash B year=$(Get-DiskFieldState $hB 'year') pollOk=$rightYearOk; A year unchanged: pre=$preYearAR now=$aYearAfterR unchanged=$aYearUnchangedR (screenshot task19-14c-details2-right-year.png)"

    # ---- Probe (b) fit, Details2 half + combined obs log ----
    try {
        Move-MouseNeutral
        Start-Sleep -Milliseconds 600
        $fit2 = Get-FitData 'Details2' $Details2RowH
        $script:FitDetails2 = $fit2.Text
        $script:FitDetails2Ok = [bool]$fit2.AllFit
        $note += "probeB-fit-details2 allFit=$($script:FitDetails2Ok) $($script:FitDetails2)"
    } catch {
        $script:FitDetails2 = "exception: $_"
        $script:FitDetails2Ok = $false
        $note += "probeB-fit-details2 exception: $_"
    }
    $gateProbeB = if ($script:FitDetailsOk -and $script:FitDetails2Ok) { 'PASS' } else { 'FAIL' }
    Log-Obs 'probe-b-row-fit' $gateProbeB "per-mode row-band fit by UIA rects (element bottom vs bandBottom=bandTop+bandHCss*dpi, tolerance 3 physical px; bandTop wrapper-derived from the row thumbnail image top minus 5 CSS px border+padding, rename-edit fallback; Details bandHCss=$DetailsRowH, Details2 bandHCss=$Details2RowH CSS px, synced with home.rs) + screenshots task19-05 (Details) / task19-14 (Details2 half-width). PASS requires stars row, year, tag input and notes (when present) unclipped in BOTH modes/columns incl. the long-path Details2 right column, whose operability is additionally proven by the details2-right-star/year core gates (real mouse/keyboard at rect centers). Compact rows hide the open/replace buttons by design (Task 2), so 'buttons reachable' is judged on the stars buttons. DETAILS: $($script:FitDetails) || DETAILS2: $($script:FitDetails2)"

    # ================= Probe (d): collision rename in ROW editor =================
    $probeDDetail = ''
    $gateProbeD = 'FAIL-DEAD'
    try {
        # Back to 1-column Details via toolbar for clean mapping.
        $invD3 = Invoke-ButtonExact $BtnDetails
        Start-Sleep -Milliseconds 1500
        $backD = Wait-DetailsRows 20
        $note += "probeD backToDetails toolbarInvoke=$invD3 rowsOk=$backD"
        $imgBD = Get-DiskImageByHash $hB
        $fileBD = "$($imgBD.fileName)"
        $visD = Ensure-AnchorVisible $fileBD
        Move-MouseNeutral
        Start-Sleep -Milliseconds 600
        # Select B by clicking its row thumbnail block. Retry
        # with the mouse parked over the pane: a hovered row's
        # <img> is replaced by the scrub div and temporarily
        # vanishes from Get-TileImages (fix-wave run-3 failure).
        $idxD = Get-RowDisplayIndex $fileBD
        $imgsD = @()
        $clickThumbD = 'never'
        for ($td = 0; $td -lt 6; $td++) {
            Move-MouseNeutral
            Start-Sleep -Milliseconds 400
            $imgsD = @(Get-TileImages)
            if ($idxD -ge 0 -and $imgsD.Count -gt $idxD) { $clickThumbD = Click-ElementCenter $imgsD[$idxD]; break }
            $clickThumbD = "try$td imgs=$($imgsD.Count) idx=$idxD"
            Start-Sleep -Milliseconds 600
        }
        if ($clickThumbD -notlike 'click=*') {
            # Fallback: click B's file-name anchor text (wrapper
            # click selects; verified via paneShowsB below).
            $anchorD = $null
            foreach ($a in @(Get-FileAnchorsGrid (Get-CurrentFileNames))) { if ("$($a.Name)" -eq $fileBD) { $anchorD = $a; break } }
            if ($null -eq $anchorD) { throw "probeD B thumb image not found and anchor missing idx=$idxD imgs=$($imgsD.Count) snapshot=$(Describe-RowSnapshot)" }
            $anchorClickD = Click-ElementCenter $anchorD.El
            $clickThumbD = "anchorFallback($anchorClickD)"
        }
        Start-Sleep -Milliseconds 900
        $paneLeftD = Get-PaneLeftX
        $paneShowsB = $false
        for ($pd = 0; $pd -lt 12 -and -not $paneShowsB; $pd++) {
            foreach ($el in (Get-AllElements (Get-Root))) {
                try {
                    $o = Get-RectObj $el
                    if ("$($o.Name)" -eq $fileBD -and $o.Cx -ge $paneLeftD) { $paneShowsB = $true; break }
                } catch {}
            }
            if (-not $paneShowsB) { Start-Sleep -Milliseconds 500 }
        }
        $note += "probeD selectB thumbClick=$clickThumbD idx=$idxD paneShowsB=$paneShowsB ensure=($visD)"
        if (-not $paneShowsB) { throw "probeD pane does not show B after row thumb click (paneLeft=$paneLeftD)" }
        # Row B rename edit -> collision target (A's current clean name).
        $renBEl = Find-RowEditEl $RenameAria $fileBD
        if ($null -eq $renBEl) { throw "probeD row B rename edit not found file=[$fileBD] snapshot=$(Describe-RowSnapshot)" }
        $colTypeHow = 'never'
        for ($cd = 1; $cd -le 3; $cd++) {
            $renBElT = Find-RowEditEl $RenameAria $fileBD
            if ($null -eq $renBElT) { $colTypeHow = "try$cd row-rename-gone"; break }
            $colTypeHow = "try$cd " + (Clear-And-TypeInto $renBElT $NewCleanName)
            $vCd = Get-EditValue (Find-RowEditEl $RenameAria $fileBD)
            $colTypeHow += " verify=[$vCd]"
            if ($vCd -eq $NewCleanName) { break }
            Start-Sleep -Milliseconds 700
        }
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 1200
        $errSeen = $null
        $rowNotes = 0; $paneNotes = 0
        for ($ed = 0; $ed -lt 30; $ed++) {
            $errSeen = Wait-Text (Get-Root) $ErrExists 2
            $paneLeftE = Get-PaneLeftX
            $rowNotes = 0; $paneNotes = 0
            foreach ($el in (Get-AllElements (Get-Root))) {
                try {
                    $nE = "$($el.Current.Name)"
                    if (-not $nE.Contains($ErrExists)) { continue }
                    $oE = Get-RectObj $el
                    if ($oE.Cx -lt $paneLeftE) { $rowNotes += 1 } else { $paneNotes += 1 }
                } catch {}
            }
            if ($rowNotes -ge 1 -or $paneNotes -ge 1) { break }
            Start-Sleep -Milliseconds 500
        }
        try { Save-FullScreenshot (Shot 'task19-15-probeD-collision-row.png') } catch {}
        $null = Dump-UIA 'probeD-collision'
        Start-Sleep -Seconds 1
        $imBDisk = Get-DiskImageByHash $hB
        $bUnchanged = ($null -ne $imBDisk -and "$($imBDisk.fileName)" -eq $fileBD)
        $renamedPathA2 = Join-Path $SrcDir "$NewCleanName.mp4"
        $oldPathB2 = Join-Path $SrcDir $fileBD
        $probeDDetail = "backToDetails=$backD; select B via row thumb ($clickThumbD, displayIdx=$idxD, paneShowsB=$paneShowsB); row rename typed [$NewCleanName] ($colTypeHow) + Enter; errorNoteSeen=[$errSeen]; error note counts by UIA position: rowEditorNotes=$rowNotes paneNotes=$paneNotes (paneLeft=$paneLeftD) — Task 2 intent was attempting-editor-only; disk B fileName=$(Get-DiskFieldState $hB 'fileName') unchanged=$bUnchanged; temp files renamedA=$(Test-Path $renamedPathA2) oldB=$(Test-Path $oldPathB2) (screenshot task19-15-probeD-collision-row.png, dump-probeD-collision.txt)"
        # PASS = note in the attempting ROW editor only, pane
        # silent (Task 2 stated intent). Mirroring in the same-item
        # pane is recorded as FAIL (observed deviation), disk-safety
        # (B unchanged) is included in the detail either way.
        $gateProbeD = if ($rowNotes -ge 1 -and $paneNotes -eq 0 -and $bUnchanged) { 'PASS' } else { 'FAIL' }
        # Esc revert in the row rename input (suppresses the note).
        $renBEl2 = Find-RowEditEl $RenameAria $fileBD
        if ($null -ne $renBEl2) {
            $null = Focus-EditEl $renBEl2
            [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
            Start-Sleep -Milliseconds 600
            $note += "probeD escRevert sent in row B rename input"
        }
    } catch {
        $probeDDetail = "exception: $_"
        $gateProbeD = 'FAIL'
        $note += "probeD exception: $_"
    }
    Log-Obs 'probe-d-pane-rename-note-mirror' $gateProbeD "collision rename triggered in B's ROW editor; observed whether same-item PANE also shows the note: $probeDDetail"

    # ================= Fix-wave-2 E1: dblclick word in row text fields must not open =================
    # Final-review finding: MetaEditor text controls leaked
    # click/dblclick to the row wrapper (dblclick word-select
    # opened the item mid-edit). Fix: controls stop propagation.
    # Evidence: real double-click at the rect center of B's row
    # rename input (over its long cleanName text) and B's row
    # notes textarea => no new process (player), Details rows
    # still present, disk fileName/timesPlayed byte-identical.
    $probeE1Detail = ''
    try {
        $imgBE1 = Get-DiskImageByHash $hB
        $fileBE1 = "$($imgBE1.fileName)"
        $visE1 = Ensure-AnchorVisible $fileBE1
        Move-MouseNeutral
        Start-Sleep -Milliseconds 600
        $preFileE1 = Get-DiskFieldState $hB 'fileName'
        $preTimesE1 = Get-DiskFieldState $hB 'timesPlayed'
        $procBeforeE1 = @((Get-Process | ForEach-Object { $_.ProcessName }) | Sort-Object -Unique)
        $renElE1 = Find-RowEditEl $RenameAria $fileBE1
        if ($null -eq $renElE1) { throw "E1 row B rename edit not found file=[$fileBE1] snapshot=$(Describe-RowSnapshot)" }
        $cE1 = Element-Center $renElE1
        $dblHow1 = Mouse-DoubleClickAt $cE1.X $cE1.Y
        Start-Sleep -Milliseconds 900
        $notesElE1 = Find-RowEditEl $NotesAria $fileBE1
        $dblHow2 = 'notes-notfound'
        if ($null -ne $notesElE1) {
            $cE1n = Element-Center $notesElE1
            $dblHow2 = Mouse-DoubleClickAt $cE1n.X $cE1n.Y
        }
        Start-Sleep -Milliseconds 1800
        $rowsAfterE1 = Test-DetailsRowsPresent
        $totalAfterE1 = Get-GridTotalNow
        $procAfterE1 = @((Get-Process | ForEach-Object { $_.ProcessName }) | Sort-Object -Unique)
        $newProcsE1 = @($procAfterE1 | Where-Object { $procBeforeE1 -notcontains $_ })
        $diskFileAfterE1 = Get-DiskFieldState $hB 'fileName'
        $diskTimesAfterE1 = Get-DiskFieldState $hB 'timesPlayed'
        $diskUnchangedE1 = ($diskFileAfterE1 -eq $preFileE1) -and ($diskTimesAfterE1 -eq $preTimesE1)
        $probeE1Detail = "in Details (1-col) after probe d; ensureAnchor=($visE1); dblclick#1 rename input ($dblHow1 at=$($cE1.X),$($cE1.Y)); dblclick#2 notes textarea ($dblHow2); after 1.8s: detailsRowsStill=$rowsAfterE1 gridTotal=$totalAfterE1 (required True/2); newProcesses=[$($newProcsE1 -join '|')] count=$($newProcsE1.Count) (required 0 = no player spawned); disk B fileName pre=[$preFileE1] now=[$diskFileAfterE1] timesPlayed pre=[$preTimesE1] now=[$diskTimesAfterE1] unchanged=$diskUnchangedE1 (an open would increment timesPlayed / spawn the player)"
        try { Save-FullScreenshot (Shot 'task19-18-fixwave2-dblclick-word.png') } catch {}
        $gateDblClickWord = if ($rowsAfterE1 -and $totalAfterE1 -eq 2 -and $diskUnchangedE1 -and $newProcsE1.Count -eq 0) { 'PASS' } else { 'FAIL' }
        # Esc revert in the row rename input (no-op value-wise;
        # clears any selection/WIP state for the next leg).
        $renElE1b = Find-RowEditEl $RenameAria $fileBE1
        if ($null -ne $renElE1b) {
            $null = Focus-EditEl $renElE1b
            [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
            Start-Sleep -Milliseconds 500
        }
    } catch {
        $probeE1Detail = "exception: $_"
        $gateDblClickWord = 'FAIL'
        $note += "fixwave2-E1 exception: $_"
    }
    Log-Gate 'fixwave2-dblclick-word-no-open' $gateDblClickWord "double-clicked a word inside B's ROW rename input and notes textarea (real mouse); item must NOT open (fix-wave-2 containment): $probeE1Detail (screenshot task19-18-fixwave2-dblclick-word.png)"

    # ================= Fix-wave-2 E2: batch click into row tag input must not toggle selection =================
    # Pre-fix: clicking the tag input in batch mode toggled that
    # row (wrapper onclick), so Enter then targeted the altered
    # selection. Post-fix the input stops click propagation:
    # select A only, click into B's tag input (count stays 1),
    # type + Enter via B's row editor => A (only) gains the tag.
    $probeE2Detail = ''
    try {
        $imgAE2 = Get-DiskImageByHash $hA
        $fileAE2 = "$($imgAE2.fileName)"
        $imgBE2 = Get-DiskImageByHash $hB
        $fileBE2 = "$($imgBE2.fileName)"
        $invBatch1 = Invoke-ButtonByName (Get-Root) 'batchModeButton'
        if (-not $invBatch1) { $invBatch1 = Invoke-ButtonExact $BtnBatch }
        Start-Sleep -Milliseconds 1200
        $bar0E2 = Get-BatchSelectedCount
        $note += "fixwave2-E2 batchEnter invoke=$invBatch1 barCount0=$bar0E2"
        if ($bar0E2 -lt 0) { throw "E2 batch bar ('N $SelSuffix') not found after entering batch mode" }
        # Select A only via its row thumbnail (batch toggle).
        $visE2 = Ensure-AnchorVisible $fileAE2
        Move-MouseNeutral
        Start-Sleep -Milliseconds 500
        $idxAE2 = Get-RowDisplayIndex $fileAE2
        $imgsE2 = @(Get-TileImages)
        if ($idxAE2 -lt 0 -or $idxAE2 -ge $imgsE2.Count) { throw "E2 A thumb not found idx=$idxAE2 imgs=$($imgsE2.Count) snapshot=$(Describe-RowSnapshot)" }
        $clickAE2 = Click-ElementCenter $imgsE2[$idxAE2]
        Start-Sleep -Milliseconds 900
        $bar1E2 = Get-BatchSelectedCount
        # Click into B's ROW tag input (real mouse) — must NOT toggle B.
        $visE2b = Ensure-AnchorVisible $fileBE2
        $tagElE2 = Find-RowEditEl $AddTagAria $fileBE2
        if ($null -eq $tagElE2) { throw "E2 B row tag input not found file=[$fileBE2] snapshot=$(Describe-RowSnapshot)" }
        $clickTagE2 = Click-ElementCenter $tagElE2
        Start-Sleep -Milliseconds 700
        $bar2E2 = Get-BatchSelectedCount
        $focusedTagE2 = $false
        try { $focusedTagE2 = $tagElE2.Current.HasKeyboardFocus } catch {}
        # Type the batch tag via B's row editor + Enter.
        Type-SlowChars $BatchTag
        $valTagE2 = Get-EditValue (Find-RowEditEl $AddTagAria $fileBE2)
        if ($valTagE2 -ne $BatchTag) {
            [System.Windows.Forms.SendKeys]::SendWait('^a')
            Start-Sleep -Milliseconds 200
            Type-SlowChars $BatchTag
            $valTagE2 = Get-EditValue (Find-RowEditEl $AddTagAria $fileBE2)
        }
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 900
        $pollAE2 = Poll-FileCond 25 { Disk-TagsContain $hA $BatchTag }
        $aHasE2 = Disk-TagsContain $hA $BatchTag
        $bHasE2 = Disk-TagsContain $hB $BatchTag
        $bar3E2 = Get-BatchSelectedCount
        $probeE2Detail = "batchEnter invoke=$invBatch1 bar0=$bar0E2 (required 0); select A via row thumb ($clickAE2 displayIdx=$idxAE2 ensure=$visE2) bar1=$bar1E2 (required 1); click into B ROW tag input ($clickTagE2 focused=$focusedTagE2 ensureB=$visE2b) bar2=$bar2E2 (required still 1 — B must NOT toggle into the selection); typed [$BatchTag] val=[$valTagE2] + Enter pollA=$pollAE2; disk by hash: A hasBatchTag=$aHasE2 B hasBatchTag=$bHasE2 (required A=True B=False — applied to original selection only); bar3=$bar3E2"
        try { Save-FullScreenshot (Shot 'task19-19-fixwave2-batch-tagclick.png') } catch {}
        $gateBatchTagClick = if ($bar0E2 -eq 0 -and $bar1E2 -eq 1 -and $bar2E2 -eq 1 -and $pollAE2 -and $aHasE2 -and -not $bHasE2) { 'PASS' } else { 'FAIL' }
        # Exit batch mode (clears selection in the toggle handler).
        $invBatch2 = Invoke-ButtonByName (Get-Root) 'batchModeButton'
        if (-not $invBatch2) { $invBatch2 = Invoke-ButtonExact $BtnBatch }
        Start-Sleep -Milliseconds 900
        $barAfterExitE2 = Get-BatchSelectedCount
        $probeE2Detail += "; batchExit invoke=$invBatch2 barAfterExit=$barAfterExitE2 (required -1 = bar gone)"
        if ($barAfterExitE2 -ne -1) { $gateBatchTagClick = 'FAIL' }
        $note += "fixwave2-E2 $probeE2Detail"
    } catch {
        $probeE2Detail = "exception: $_"
        $gateBatchTagClick = 'FAIL'
        $note += "fixwave2-E2 exception: $_"
        try {
            $null = Invoke-ButtonByName (Get-Root) 'batchModeButton'
            Start-Sleep -Milliseconds 600
        } catch {}
    }
    Log-Gate 'fixwave2-batch-taginput-click' $gateBatchTagClick "batch mode: click into a row tag input must not toggle batch selection; Enter applies to the originally selected set only: $probeE2Detail (screenshot task19-19-fixwave2-batch-tagclick.png)"

    # ================= Back to Thumbnail intact =================
    $invThumb2 = Invoke-ButtonExact $BtnThumb
    $thumbOk2 = Wait-GridTotal 2 25
    Start-Sleep -Milliseconds 1500
    Move-MouseNeutral
    Start-Sleep -Milliseconds 600
    $imgsT = @(Get-TileImages)
    $titlesT = @(Get-TileTitleRects)
    $imgAT2 = Get-DiskImageByHash $hA; $imgBT2 = Get-DiskImageByHash $hB
    $titleHitA = $false; $titleHitB = $false
    foreach ($t in $titlesT) {
        if (Title-Matches "$($t.Name)" "$(Get-HubTitle $imgAT2)") { $titleHitA = $true }
        if (Title-Matches "$($t.Name)" "$(Get-HubTitle $imgBT2)") { $titleHitB = $true }
    }
    $note += "thumbReturn invoke=$invThumb2 gridTotalOk=$thumbOk2 total=$(Get-GridTotalNow) tileImages=$($imgsT.Count) titleA=$titleHitA titleB=$titleHitB titles=[$($titlesT.Name -join '|')]"
    try { Save-FullScreenshot (Shot 'task19-16-thumbnail-return.png') } catch {}
    $gateThumbReturn = if ($invThumb2 -and $thumbOk2 -and $imgsT.Count -ge 2 -and $titleHitA -and $titleHitB) { 'PASS' } else { 'FAIL' }
    Log-Gate 'thumbnail-return-intact' $gateThumbReturn "toolbar Thumbnail exact invoke=$invThumb2; grid total 2 ok=$thumbOk2; tile images=$($imgsT.Count) (required >=2); both titles present A=$titleHitA B=$titleHitB (screenshot task19-16-thumbnail-return.png)"

    # ================= Details PANE spot-check: year (extraction regression) =================
    $imgAP = Get-DiskImageByHash $hA
    $selP = Select-ItemByDiskImage $imgAP 'A-pane-year'
    $note += "paneYearSelect=$selP preDiskYear=$(Get-DiskFieldState $hA 'year')"
    $yrSnap0 = Get-GridEditsByName $YearAria
    $note += "paneYearEdits grid=$($yrSnap0.Grid.Count) pane=$($yrSnap0.Pane.Count) paneLeft=$($yrSnap0.PaneLeft)"
    if ($yrSnap0.Pane.Count -lt 1) { throw "pane year input not found" }
    $yrTypeHow = 'never-verified'
    $yrOk = $false
    for ($py = 1; $py -le 3 -and -not $yrOk; $py++) {
        $yrSnapT = Get-GridEditsByName $YearAria
        if ($yrSnapT.Pane.Count -lt 1) { $yrTypeHow = "try$py pane-year-gone"; break }
        $yrTypeHow = "try$py " + (Clear-And-TypeInto $yrSnapT.Pane[0].El $PaneYear)
        $vPy = Get-EditValue (Get-GridEditsByName $YearAria).Pane[0].El
        $yrTypeHow += " verify=[$vPy]"
        if ($vPy -ne $PaneYear) { Start-Sleep -Milliseconds 700; continue }
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 600
        $yrOk = Poll-FileCond 20 {
            $im2 = Get-DiskImageByHash $hA
            return ($null -ne $im2 -and $null -ne $im2.PSObject.Properties['year'] -and "$($im2.year)" -eq $PaneYear)
        }
        $yrTypeHow += " diskPoll=$yrOk"
    }
    $note += "paneYear type=$yrTypeHow diskYearA=$(Get-DiskFieldState $hA 'year')"
    try { Save-FullScreenshot (Shot 'task19-17-pane-year.png') } catch {}
    $gatePaneYear = if ($yrOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'pane-year-disk-regression' $gatePaneYear "details PANE (extracted MetaEditor) spot-check: selected A ($selP), pane year input (gridEdits=$($yrSnap0.Grid.Count) paneEdits=$($yrSnap0.Pane.Count)) typed [$PaneYear] ($yrTypeHow) + Enter; disk re-read by hash year=$(Get-DiskFieldState $hA 'year') pollOk=$yrOk (screenshot task19-17-pane-year.png)"

    # ================= Clean close =================
    [void](Clean-Close 'launch1')
    $proc = $null
    $hubFinal = (Read-JsonRetry $HubPath 15).Json
    $note += "afterCloseDiskImages=$(if ($null -ne $hubFinal) { @($hubFinal.images).Count } else { 'unreadable' }) finalA file=$(Get-DiskFieldState $hA 'fileName') stars=$(Get-DiskFieldState $hA 'stars') year=$(Get-DiskFieldState $hA 'year') tags=$(Get-DiskTagsStr $hA); finalB file=$(Get-DiskFieldState $hB 'fileName') tags=$(Get-DiskTagsStr $hB)"
    Log-Step 'clean-close' 'PASS' "clean X exit after all legs"

    $allCore = @($gateInputDirs,$gateSetupRename,$gateDetailsToolbar,$gateCtrl4,$gateRowStars,$gateProbeA,$gateCtrl5,$gateDetails2Cols,$gateDetails2RightStar,$gateDetails2RightYear,$gateDblClickWord,$gateBatchTagClick,$gateThumbReturn,$gatePaneYear)
    $corePass = ($allCore -notcontains 'FAIL') -and ($allCore -notcontains 'FAIL-DEAD')
    $pass = $corePass
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task19-99-failure.png') }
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
    journey = 'task19-details-views'
    pass = $pass
    corePass = $corePass
    gates = ($gateResults -join '; ')
    obs = ($obsResults -join '; ')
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
Write-Output "OBS:"
foreach ($g in $obsResults) { Write-Output "  $g" }
if ($pass) { exit 0 } else { exit 1 }
