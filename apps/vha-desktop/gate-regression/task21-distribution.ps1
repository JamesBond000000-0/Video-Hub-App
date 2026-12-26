# Task 21 (Phase 4 distribution): GUI verification of the packaged
# layouts (portable payload folder, .vha2 cold open, single instance
# with launch forwarding, window-state restore, NSIS installer) on
# throwaway TEMP copies. No app source changes; defects recorded
# honestly.
#
# Payload: a fresh COPY of apps/vha-desktop/dist/payload (built by
# packaging/build-payload.ps1 before this run) under
# %TEMP%\opencode\task21-dist\payload\ -- every launch runs the copy,
# never the repo dist in place. The copy gets a `portable` marker
# FILE beside the exe (Task 1 carry-forward) and a settings.json COPY
# seeded beside the exe (from the guarded portable settings; the
# copy's appState.currentVhaFile is blanked to "" byte-level in the
# copy only, so startup can never open the guarded original -- the
# original's SHA is asserted before/after regardless).
# PORTABLE_EXECUTABLE_DIR is NOT set by this script for any leg:
# portable detection from the marker/settings beside the exe is the
# feature under test, so the variable is removed from this process
# environment (saved and restored at the end) and every child
# inherits its absence.
#
# Legs:
# (a) Portable payload: launch the temp payload exe (marker +
#     seeded settings copy), change a setting through the UI (dark
#     mode checkbox on the Settings screen; save-on-change writes
#     the payload settings.json copy), wizard-import ONE designated
#     copy of a dioxus-spike-videos mp4 from a flat temp source
#     layout, thumbnails/filmstrips generate via the bundled ffmpeg
#     beside the exe (asset files asserted in the copy hub's asset
#     folder), and the face settings screen shows PRE-SCAN
#     provider info without a failed-provider ORT attempt (ORT
#     provider resolution itself is explicitly uncovered: no scan
#     is run and no model packs are placed). The APPDATA settings
#     (%APPDATA%\video-hub-app-2\settings.json) SHA must be
#     unchanged across the leg.
# (b) Cold open: close; relaunch the payload exe with argv = a
#     DIFFERENT temp-copy hub B (cloned from wizard hub A after leg
#     (a): hubName rewritten, inputDirs asserted == temp source,
#     asset folder copied). Hub B opens although settings still
#     point at hub A before the launch. Primary observable: the
#     settings hub pointer in the payload settings copy (written
#     save-on-change the moment a hub opens) moves A -> B, plus the
#     grid assert and hub A's file name absent from the UI. The
#     transient "hub opened: <path>" status line is recorded when
#     seen (later status updates overwrite it; run 1 missed it
#     entirely behind a 60s post-hoc wait, hence the pointer).
# (c) Single instance: with the leg-(b) process running, launch a
#     second payload exe with hub A's .vha2 argv => the second
#     process exits 0 (pid wait; exactly one payload process
#     remains) and the first process opens hub A (settings pointer
#     B -> A + grid assert, same observables as (b)). Launch a
#     second exe with NO argument => it exits 0, the first process
#     is unaffected, and the pointer still names hub A.
# (d) Window state (fix-wave extended): record outer rect
#     (GetWindowRect) AND client screen rect (GetClientRect +
#     ClientToScreen), move+resize via SetWindowPos, clean close
#     (the close handler persists window-state.json beside
#     settings.json), relaunch => all four edges of BOTH rects
#     restored within 4px. Two further UNTOUCHED close->relaunch
#     trips must hold the same ≤4px (no compounding drift). A
#     maximized round-trip is a core gate: IsZoomed before/after
#     plus outer+client edges within 4px.
# (e) Installer: if makensis is on PATH, build
#     VideoHubApp3-Setup.exe, silent-install to a temp target,
#     assert exe+sidecars present, read the HKCU ProgID
#     registration, silent-uninstall, assert the install dir is
#     gone. If makensis is absent (SKIP-ENV): script inspection
#     only -- the .nsi payload File lines must match the Task 1
#     payload layout and the ProgID/open-command registry forms
#     must be present textually; no install is exercised.
# Clean X exits throughout (except the intentional duplicate
# launches of leg (c), which must exit 0 by design). Guarded
# originals (hub + portable settings; Downloads path preferred
# when present, else the %TEMP% copy, path logged) must keep their
# known SHA-256s; the APPDATA settings SHA and the absence of an
# APPDATA window-state.json are asserted across portable legs.
# Downloads\aniota is never opened or scanned. Evidence (JSONL +
# screenshots + UIA dumps) -> task21-out/ (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnStats    = JP @(0x7D71,0x8A08)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$DarkBoxName = 'dark mode'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$KnownSettingsSha = '49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F'
$SpikeDir    = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubAName    = 'dioxus task21 hubA'
$HubBName    = 'dioxus task21 hubB'
$PayloadFiles = @('vha-desktop.exe', 'ffmpeg.exe', 'ffprobe.exe', 'onnxruntime.dll', 'onnxruntime_providers_shared.dll')

$AppDir      = Split-Path $PSScriptRoot -Parent
$PayloadSrc  = Join-Path $AppDir 'dist\payload'
$OutDir      = Join-Path $PSScriptRoot 'task21-out'
$WorkDir     = Join-Path $env:TEMP 'opencode\task21-dist'
$PayloadDir  = Join-Path $WorkDir 'payload'
$PayloadExe  = Join-Path $PayloadDir 'vha-desktop.exe'
$PayloadSettings = Join-Path $PayloadDir 'settings.json'
$MarkerFile  = Join-Path $PayloadDir 'portable'
$Sidecar     = Join-Path $PayloadDir 'window-state.json'
$SrcDir      = Join-Path $WorkDir 'src'
$HubOut      = Join-Path $WorkDir 'hub-out'
$HubAPath    = Join-Path $HubOut "$HubAName.vha2"
$AssetA      = Join-Path $HubOut "vha-$HubAName"
$HubBPath    = Join-Path $HubOut "$HubBName.vha2"
$AssetB      = Join-Path $HubOut "vha-$HubBName"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$AppDataSettings = Join-Path $env:APPDATA 'video-hub-app-2\settings.json'
$AppDataSidecar  = Join-Path $env:APPDATA 'video-hub-app-2\window-state.json'
$WindowTitle = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task21-distribution-results.jsonl'
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT21 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T21 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT21 rect);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT21 rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref RECT21 rect);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
}
"@

$script:Hwnd = [IntPtr]::Zero
$script:CurProc = $null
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
function Log-Obs([string]$gate, [string]$result, [string]$detail) {
    # Observations: recorded like gates but excluded from corePass.
    $line = "obs=$gate result=$result $detail"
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
    $r = New-Object RECT21
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T21]::GetWindowRect($script:Hwnd, [ref]$r) }
    return $r
}
function Rect-Str($r) { return "$($r.Left),$($r.Top)-$($r.Right),$($r.Bottom) ($($r.Right-$r.Left)x$($r.Bottom-$r.Top))" }
function Get-ClientSizeStr {
    $r = New-Object RECT21
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T21]::GetClientRect($script:Hwnd, [ref]$r) }
    return "$($r.Right-$r.Left)x$($r.Bottom-$r.Top) (rect=$($r.Left),$($r.Top)-$($r.Right),$($r.Bottom))"
}
function Get-ClientScreenRectObj {
    # Client rect in screen coordinates: GetClientRect gives the
    # size (origin 0,0); ClientToScreen on a RECT21 converts its
    # first two fields (Left,Top) as the POINT. Right/Bottom are
    # recomputed from the converted origin + size.
    $c = New-Object RECT21
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T21]::GetClientRect($script:Hwnd, [ref]$c) }
    $p = New-Object RECT21
    $p.Left = $c.Left; $p.Top = $c.Top
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T21]::ClientToScreen($script:Hwnd, [ref]$p) }
    return [PSCustomObject]@{ Left = $p.Left; Top = $p.Top; Right = $p.Left + ($c.Right - $c.Left); Bottom = $p.Top + ($c.Bottom - $c.Top) }
}
function Rect-Diffs($a, $b) {
    return @{ L = [Math]::Abs($a.Left - $b.Left); T = [Math]::Abs($a.Top - $b.Top); R = [Math]::Abs($a.Right - $b.Right); B = [Math]::Abs($a.Bottom - $b.Bottom) }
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
function Find-ButtonsByName($root, [string]$name) {
    $out = @()
    foreach ($b in (Get-Buttons $root)) {
        try { if ($b.Current.Name -eq $name -or $b.Current.Name.Contains($name)) { $out += $b } } catch {}
    }
    return $out
}
function Find-CheckboxByName($root, [string]$name) {
    foreach ($el in (Get-ElementsByType $root 'ControlType.CheckBox')) {
        try { if ($el.Current.Name -eq $name) { return $el } } catch {}
    }
    return $null
}
function Element-Center($el) {
    $r = $el.Current.BoundingRectangle
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = $r.Width; H = $r.Height }
}
function Ensure-Foreground {
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([Win32T21]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T21]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T21]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T21]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T21]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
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
    # stale-element Invoke failures (task15/18 precedent).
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
function Find-ElementByTextContains([string]$needle) {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try { $n = $el.Current.Name; if ($n -and $n.Contains($needle)) { return @{ El = $el; Name = $n } } } catch {}
    }
    return $null
}
function Get-AllNames {
    $out = @()
    foreach ($el in (Get-AllElements (Get-Root))) {
        try { $n = $el.Current.Name; if ($n) { $out += $n } } catch {}
    }
    return $out
}
function Wait-Text([string]$needle, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { $t = Test-TextPresent (Get-Root) $needle; if ($t) { return $t } } catch {}
        Start-Sleep -Milliseconds 400
    }
    return $null
}
function Wait-GridOf([int]$of, [int]$seconds) {
    # Matches any "rendering ... of <of>" status text; returns the
    # exact text found (recorded), so no format is hardcoded.
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        foreach ($n in (Get-AllNames)) {
            if ($n -match '^\d+-\d+ / \d+' -and $n -match ("/ " + $of + "\b")) { return $n }
        }
        Start-Sleep -Milliseconds 500
    }
    return $null
}
function Read-PointerNow {
    try {
        $j = [System.IO.File]::ReadAllText($PayloadSettings) | ConvertFrom-Json
        return "$($j.appState.currentVhaFile)"
    } catch { return $null }
}
function Wait-HubPointer([string]$expectPath, [string]$fileNeedle, [int]$seconds) {
    # Primary hub-open observable: the settings hub pointer in the
    # payload settings.json copy (save-on-change writes it the
    # moment a hub opens). The transient "hub opened: <path>"
    # status line is also captured when seen (it is usually
    # overwritten quickly by later status updates) and recorded.
    $deadline = (Get-Date).AddSeconds($seconds)
    $transient = $null
    $now = $null
    while ((Get-Date) -lt $deadline) {
        $now = Read-PointerNow
        if ($null -eq $transient) {
            foreach ($n in (Get-AllNames)) {
                if ($n.Contains($fileNeedle)) { $transient = $n; break }
            }
        }
        if ($now -eq $expectPath) { return @{ PointerOk = $true; Transient = $transient; PointerNow = $now } }
        Start-Sleep -Milliseconds 300
    }
    return @{ PointerOk = $false; Transient = $transient; PointerNow = $now }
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
        if ($null -ne $dlg2) { [void][Win32T21]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
    $r = New-Object RECT21
    [void][Win32T21]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24; $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=$(Rect-Str $r)"
}
function Wait-Exited($proc, [int]$seconds) {
    $exited = $proc.WaitForExit($seconds * 1000)
    try { $proc.Refresh() } catch {}
    return $exited
}
function Wait-HeaderReady([int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try {
            $root = Get-Root
            $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
            if (($names -contains $BtnHome) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings) -and ($names -contains $BtnPersons) -and ($names -contains $BtnStats)) { return $true }
        } catch {}
        Start-Sleep -Milliseconds 500
    }
    return $false
}
function Launch-Payload([string[]]$ArgList) {
    # PORTABLE_EXECUTABLE_DIR must stay absent in this process so the
    # child inherits its absence (detection is the feature under
    # test); assert it on every launch.
    if ($null -ne $env:PORTABLE_EXECUTABLE_DIR -and $env:PORTABLE_EXECUTABLE_DIR -ne '') {
        throw "PORTABLE_EXECUTABLE_DIR is set in the script environment; portable legs must run with it unset (found: $env:PORTABLE_EXECUTABLE_DIR)"
    }
    if ($ArgList -and $ArgList.Count -gt 0) {
        $p = Start-Process -FilePath $PayloadExe -ArgumentList $ArgList -PassThru
    } else {
        $p = Start-Process -FilePath $PayloadExe -PassThru
    }
    $h = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $h -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        if ($p.HasExited) { throw "payload exe exited during launch, code=$(try{$p.ExitCode}catch{'+'}) args=[$($ArgList -join ' ')]" }
        if ($p.MainWindowTitle -eq $WindowTitle) { $h = $p.MainWindowHandle }
    }
    if ($h -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
    $script:Hwnd = $h
    $script:CurProc = $p
    [void][Win32T21]::SetForegroundWindow($h)
    if (-not (Wait-HeaderReady 120)) { throw "header buttons not ready" }
    # Deliberately NO maximize: leg (d) window-state restore needs a
    # deterministic normal-geometry round trip (task6-settings-smoke
    # proved the flows below at default window size).
    $wr = Get-WindowRectSafe
    $script:note += "launch pid=$($p.Id) args=[$($ArgList -join ' ')] rect0=$(Rect-Str $wr) visible=$([Win32T21]::IsWindowVisible($h)) zoomed=$([Win32T21]::IsZoomed($h))"
    return @{ Proc = $p; Hwnd = $h }
}
function Clean-Close([string]$label) {
    $proc = $script:CurProc
    if ($null -eq $proc) { throw "${label}: no current process to close" }
    $clickInfo = Click-CloseX $script:Hwnd
    $exited = Wait-Exited $proc 25
    $code = try { $proc.ExitCode } catch { '+' }
    $script:note += "$label close: $clickInfo exited=$exited exitCode=$code"
    if (-not $exited) { throw "$label process did not exit after clean close" }
    $script:CurProc = $null
    $script:Hwnd = [IntPtr]::Zero
    return $exited
}
function Wait-RectStable([int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $prev = Rect-Str (Get-WindowRectSafe)
    $stable = 1
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 400
        $cur = Rect-Str (Get-WindowRectSafe)
        if ($cur -eq $prev) { $stable++; if ($stable -ge 3) { break } } else { $stable = 1; $prev = $cur }
    }
    return (Get-WindowRectSafe)
}
function Get-PayloadProcCount {
    $list = @(Get-CimInstance Win32_Process -Filter "Name='vha-desktop.exe'" -ErrorAction SilentlyContinue | Where-Object { $_.ExecutablePath -eq $PayloadExe })
    return $list
}
# ---- disk helpers (always re-read copies from disk) ----
function Read-JsonRetry([string]$path, [int]$retrySec = 10) {
    $deadline = (Get-Date).AddSeconds($retrySec)
    $lastErr = $null
    while ($true) {
        try {
            $json = [System.IO.File]::ReadAllText($path) | ConvertFrom-Json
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
function Read-PayloadSettings { return (Read-JsonRetry $PayloadSettings 10).Json }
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

$pass = $false
$coreGates = @{}
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
$prevPortableSet = Test-Path Env:\PORTABLE_EXECUTABLE_DIR
$proc = $null
try {
    # Portable legs run with PORTABLE_EXECUTABLE_DIR unset (detection
    # is the feature under test); save + remove, restore in finally.
    Remove-Item Env:\PORTABLE_EXECUTABLE_DIR -ErrorAction SilentlyContinue
    $note += "env PORTABLE_EXECUTABLE_DIR presentAfterRemoval=$(Test-Path Env:\PORTABLE_EXECUTABLE_DIR) prevSet=$prevPortableSet prev=[$prevPortable]"

    $freeGB = [Math]::Round((Get-PSDrive C).Free / 1GB, 1)
    $note += "diskFreeGB=$freeGB vcHubPathUsed=$VcHub downloadsHubExists=$(Test-Path $DownloadsVcHub) payloadSrc=$PayloadSrc"
    foreach ($f in @($VcHub, $VcSettings, $SpikeDir, $PayloadSrc)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }
    foreach ($f in $PayloadFiles) {
        if (-not (Test-Path (Join-Path $PayloadSrc $f))) { throw "payload src file missing: $f (run packaging/build-payload.ps1 first)" }
    }
    $runningBefore = @(Get-Process vha-desktop -ErrorAction SilentlyContinue)
    $note += "vhaDesktopProcsBefore=$(@($runningBefore).Count)$(if (@($runningBefore).Count) { ' pids=' + (($runningBefore | ForEach-Object { $_.Id }) -join '|') })"
    if (@($runningBefore).Count -gt 0) { throw "vha-desktop already running before task21; single-instance leg would be invalid" }

    # ---- guards BEFORE ----
    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $appDataShaBefore = if (Test-Path $AppDataSettings) { (Get-FileHash $AppDataSettings -Algorithm SHA256).Hash } else { 'ABSENT' }
    $appDataSidecarBefore = Test-Path $AppDataSidecar
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings appDataSettings=$AppDataSettings appDataShaBefore=$appDataShaBefore appDataSidecarExistsBefore=$appDataSidecarBefore"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF...04B value BEFORE journey (asserted)" }
    if ($vcSettingsShaBefore -ne $KnownSettingsSha) { throw "guarded settings SHA differs from known 49386FF0...24F value BEFORE journey (asserted)" }
    $regPre = Test-Path 'HKCU:\Software\Classes\.vha2'
    $note += "registry HKCU .vha2 existsBefore=$regPre"
    $makensisCmd = Get-Command makensis -ErrorAction SilentlyContinue
    $makensisCommon = @('C:\Program Files (x86)\NSIS\makensis.exe', 'C:\Program Files\NSIS\makensis.exe') | Where-Object { Test-Path $_ }
    $note += "makensis onPath=$(if ($makensisCmd) { $makensisCmd.Source } else { 'ABSENT' }) commonPaths=$(if ($makensisCommon) { $makensisCommon -join '|' } else { 'none' })"

    # ---- spike designated copy BEFORE (listing/reads only) ----
    $spikeMp4s = Assert-SpikeListing 'before'
    $designated = @($spikeMp4s | Where-Object { $_.Name -like 'Jeremy Zucker*' })
    if ($designated.Count -ne 1) { throw "designated spike copy (Jeremy Zucker) not uniquely found: count=$($designated.Count)" }
    $spikeShaBefore = @{}
    foreach ($m in $spikeMp4s) { $spikeShaBefore[$m.FullName] = (Get-FileHash $m.FullName -Algorithm SHA256).Hash }
    $note += "spikeCopies=$(($spikeMp4s | ForEach-Object { "$($_.FullName) size=$($_.Length) sha=$($spikeShaBefore[$_.FullName])" }) -join '; ')"

    # ---- fresh temp payload copy + marker + settings seed ----
    if (Test-Path $WorkDir) { Remove-Item $WorkDir -Recurse -Force }
    New-Item -ItemType Directory -Path $PayloadDir | Out-Null
    New-Item -ItemType Directory -Path $SrcDir | Out-Null
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    foreach ($f in $PayloadFiles) {
        Copy-Item (Join-Path $PayloadSrc $f) (Join-Path $PayloadDir $f)
        $srcSha = (Get-FileHash (Join-Path $PayloadSrc $f) -Algorithm SHA256).Hash
        $dstSha = (Get-FileHash (Join-Path $PayloadDir $f) -Algorithm SHA256).Hash
        $note += "payloadCopy $f size=$((Get-Item (Join-Path $PayloadDir $f)).Length) sha=$dstSha matchesSrc=$($dstSha -eq $srcSha)"
        if ($dstSha -ne $srcSha) { throw "payload copy SHA mismatch for $f" }
    }
    New-Item -ItemType File -Path $MarkerFile | Out-Null
    $note += "portableMarker=$MarkerFile isFile=$((Get-Item $MarkerFile).PSIsContainer -eq $false)"
    # Settings seed: byte-level copy of the guarded settings with
    # only appState.currentVhaFile blanked in the COPY (startup must
    # never open the guarded original). UTF8 without BOM.
    $seedRaw = [System.IO.File]::ReadAllText($VcSettings)
    $seedBefore = $null
    try { $seedBefore = ($seedRaw | ConvertFrom-Json).appState.currentVhaFile } catch {}
    $seedNew = $seedRaw -replace '"currentVhaFile":"[^"]*"', '"currentVhaFile":""'
    if ($seedNew -eq $seedRaw) { $note += "seedRewrite currentVhaFile pattern not matched (left copy byte-identical)" }
    [System.IO.File]::WriteAllText($PayloadSettings, $seedNew, $utf8NoBom)
    $seedJson = (Read-JsonRetry $PayloadSettings 10).Json
    $seedDark = $seedJson.buttonSettings.darkMode.toggled
    $targetDark = -not [bool]$seedDark
    $note += "settingsSeed copySha=$((Get-FileHash $PayloadSettings -Algorithm SHA256).Hash) origSha=$vcSettingsShaBefore currentVhaFileBefore=[$seedBefore] currentVhaFileSeeded=[$($seedJson.appState.currentVhaFile)] darkSeed=$seedDark darkTarget=$targetDark"
    if ($seedJson.appState.currentVhaFile -ne '') { throw "settings seed currentVhaFile not blanked in the copy" }
    # One designated copy flat in the temp source layout.
    Copy-Item $designated[0].FullName (Join-Path $SrcDir $designated[0].Name)
    $srcFiles = @(Get-ChildItem $SrcDir -File)
    $note += "tempSrc=$SrcDir files=$(($srcFiles | ForEach-Object { "$($_.Name)($($_.Length))" }) -join '|')"
    if ($srcFiles.Count -ne 1) { throw "temp source does not hold exactly the one designated copy" }
    foreach ($k in $spikeShaBefore.Keys) {
        $now = (Get-FileHash $k -Algorithm SHA256).Hash
        if ($now -ne $spikeShaBefore[$k]) { throw "spike mp4 SHA changed during temp copy (forbidden): $k" }
    }
    Log-Step 'setup' 'PASS' "payload copy (5 files, SHAs match src) + portable marker + settings seed (currentVhaFile blanked in copy only) + one designated source copy; PORTABLE_EXECUTABLE_DIR unset in script env"

    # ================= Leg (a): portable payload =================
    $la = Launch-Payload @()
    $proc = $la.Proc
    try { Save-FullScreenshot (Shot 'task21-a0-launch.png') } catch {}

    # Setting change via UI: dark mode checkbox (task6 precedent:
    # TogglePattern, save-on-change persists immediately).
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "settings button not invoked (leg a)" }
    Start-Sleep -Milliseconds 1800
    $cb = $null
    for ($i = 0; $i -lt 60 -and $null -eq $cb; $i++) {
        $cb = Find-CheckboxByName (Get-Root) $DarkBoxName
        if ($null -eq $cb) { Start-Sleep -Milliseconds 500 }
    }
    if ($null -eq $cb) { throw "dark mode checkbox not found on settings screen (leg a)" }
    $cbStateBefore = "$($cb.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState)"
    $darkHow = ''
    try {
        $cb.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
        $darkHow = 'togglepattern'
    } catch {
        $c = Element-Center $cb
        Mouse-Click $c.X $c.Y
        $darkHow = "click($($c.X),$($c.Y))"
    }
    $darkPoll = Poll-FileCond 30 {
        $j = (Read-JsonRetry $PayloadSettings 5).Json
        return ($null -ne $j -and [bool]$j.buttonSettings.darkMode.toggled -eq $targetDark)
    }
    $jNow = Read-PayloadSettings
    $appDataShaMidA = (Get-FileHash $AppDataSettings -Algorithm SHA256).Hash
    $note += "legA darkCheckbox stateBefore=$cbStateBefore how=$darkHow darkOnPayloadWhileRunning=$(try{$jNow.buttonSettings.darkMode.toggled}catch{'?'}) target=$targetDark poll=$darkPoll appDataShaWhileRunning=$appDataShaMidA unchanged=$($appDataShaMidA -eq $appDataShaBefore)"
    try { Save-FullScreenshot (Shot 'task21-a1-settings-dark.png') } catch {}
    try { $null = Dump-UIA 'a-settings' } catch {}
    $gateDarkLive = ($darkPoll -and [bool]$jNow.buttonSettings.darkMode.toggled -eq $targetDark)
    $gLive = if ($gateDarkLive) { 'PASS' } else { 'FAIL' }
    Log-Gate 'a-settings-locality-live' $gLive "UI dark-mode toggle ($darkHow, before=$cbStateBefore) persisted to payload settings.json copy while running (toggled=$($jNow.buttonSettings.darkMode.toggled) target=$targetDark poll=$darkPoll); APPDATA settings SHA unchanged while running=$($appDataShaMidA -eq $appDataShaBefore)"

    # Back home, then wizard import of the one designated copy.
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "home button not invoked after settings (leg a)" }
    Start-Sleep -Milliseconds 1200
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked (leg a)" }
    Start-Sleep -Milliseconds 1200
    $root = Get-Root
    $setHow = Set-EditValue $root $AriaHubName $HubAName
    $note += "legA hubNameSet=$setHow value=$HubAName"
    Start-Sleep -Milliseconds 600
    $root = Get-Root
    $selectButtons = @(Find-ButtonsByName $root $BtnSelect)
    if ($selectButtons.Count -lt 1) { throw "source folder button not found (leg a)" }
    $sortedSel = @($selectButtons | Sort-Object { $_.Current.BoundingRectangle.Y })
    $null = Scroll-IntoView $sortedSel[0]
    Start-Sleep -Milliseconds 300
    $sortedSel[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1800
    $pick1 = Pick-FolderViaDialog $SrcDir
    $note += "legA sourcePick=$pick1"
    Start-Sleep -Milliseconds 1500
    $srcText = Wait-Text $SrcDir 10
    $note += "legA sourcePathShown=[$srcText]"
    if ($null -eq $srcText) { throw "source path not shown after folder pick (leg a)" }
    $root = Get-Root
    $changeButtons = @(Find-ButtonsByName $root $BtnChange)
    $outputInvoked = $false
    if ($changeButtons.Count -ge 1) {
        $sortedDesc = @($changeButtons | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending)
        $sortedDesc[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $outputInvoked = $true
    } elseif (Invoke-ButtonByName $root $BtnSelect) { $outputInvoked = $true }
    if (-not $outputInvoked) { throw "output folder button not invoked (leg a)" }
    Start-Sleep -Milliseconds 1800
    $pick2 = Pick-FolderViaDialog $HubOut
    $note += "legA outputPick=$pick2"
    Start-Sleep -Milliseconds 1500
    $outText = Test-TextPresent (Get-Root) $HubOut
    $note += "legA outputPathShown=[$outText]"
    if ($null -eq $outText) { throw "output path not shown after folder pick (leg a)" }
    $createEnabled = $false
    foreach ($b in (Get-Buttons (Get-Root))) { try { if ($b.Current.Name -eq $BtnCreate) { $createEnabled = [bool]$b.Current.IsEnabled } } catch {} }
    $note += "legA createEnabledAfterFill=$createEnabled"
    if (-not $createEnabled) { throw "Create button not enabled after fill (leg a)" }
    [void][Win32T21]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task21-a2-wizard-filled.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked (leg a)" }
    $gridA = Wait-GridOf 1 300
    $note += "legA gridAfterWizard=[$gridA]"
    if ($null -eq $gridA) { throw "grid with 1 item never appeared after wizard import (leg a)" }
    $hubOkPoll = Poll-FileCond 120 {
        try {
            $j = [System.IO.File]::ReadAllText($HubAPath) | ConvertFrom-Json
            if (@($j.images).Count -ne 1) { return $false }
            if ($null -eq $j.images[0].PSObject.Properties['screens']) { return $false }
            return $true
        } catch { return $false }
    }
    $note += "legA diskHubPoll=$hubOkPoll hubPath=$HubAPath"
    if (-not $hubOkPoll) { throw "copy hub A on disk does not hold 1 image with screens after wizard import (leg a)" }
    $assetPoll = Poll-FileCond 240 {
        $td = Join-Path $AssetA 'thumbnails'
        $fd = Join-Path $AssetA 'filmstrips'
        $tc = if (Test-Path $td) { @(Get-ChildItem $td -Filter *.jpg) } else { @() }
        $fc = if (Test-Path $fd) { @(Get-ChildItem $fd -Filter *.jpg) } else { @() }
        return ($tc.Count -ge 1 -and $fc.Count -ge 1)
    }
    $thumbFiles = @(); $filmFiles = @()
    $thumbDir = Join-Path $AssetA 'thumbnails'; $filmDir = Join-Path $AssetA 'filmstrips'
    if (Test-Path $thumbDir) { $thumbFiles = @(Get-ChildItem $thumbDir -File) }
    if (Test-Path $filmDir) { $filmFiles = @(Get-ChildItem $filmDir -File) }
    $note += "legA assetsPoll=$assetPoll thumbnails=$(($thumbFiles | ForEach-Object { "$($_.Name)($($_.Length))" }) -join '|') filmstrips=$(($filmFiles | ForEach-Object { "$($_.Name)($($_.Length))" }) -join '|') assetDir=$AssetA payloadFfmpegExists=$(Test-Path (Join-Path $PayloadDir 'ffmpeg.exe'))"
    try { Save-FullScreenshot (Shot 'task21-a3-grid-after-wizard.png') } catch {}
    $hubAJson = (Read-JsonRetry $HubAPath 20).Json
    if ($null -eq $hubAJson) { throw "copy hub A not readable after wizard import (leg a)" }
    $dirProps = @($hubAJson.inputDirs.PSObject.Properties)
    $p0 = if ($dirProps.Count -ge 1) { "$($dirProps[0].Value.path)" } else { '' }
    $inputAOk = ($dirProps.Count -eq 1) -and ($p0.TrimEnd('\') -eq $SrcDir.TrimEnd('\'))
    $note += "legA hubA images=$(@($hubAJson.images).Count) hash=$($hubAJson.images[0].hash) screens=$($hubAJson.images[0].screens) fileName=$($hubAJson.images[0].fileName) inputDirsCount=$($dirProps.Count) path0=[$p0] exact=$inputAOk"
    $gateWizard = ($hubOkPoll -and $assetPoll -and $inputAOk -and $thumbFiles.Count -ge 1 -and $filmFiles.Count -ge 1)
    $gWizard = if ($gateWizard) { 'PASS' } else { 'FAIL' }
    Log-Gate 'a-wizard-thumbnails' $gWizard "1 designated copy wizard-imported from temp source; grid=[$gridA]; disk hub A holds 1 image (screens=$($hubAJson.images[0].screens)) with inputDirs exact=$inputAOk [$p0]; asset files in copy hub folder: thumbnails=$($thumbFiles.Count) filmstrips=$($filmFiles.Count) poll=$assetPoll (bundled ffmpeg beside exe exists=$(Test-Path (Join-Path $PayloadDir 'ffmpeg.exe'))); screenshot task21-a3-grid-after-wizard.png"

    # Face settings screen: provider info without ORT error.
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "settings button not invoked for face check (leg a)" }
    Start-Sleep -Milliseconds 1500
    $providerText = Wait-Text (JP @(0x4F7F,0x7528,0x4E2D,0x306E,0x30D7,0x30ED,0x30D0,0x30A4,0x30C0)) 60
    $providerEl = Find-ElementByTextContains (JP @(0x4F7F,0x7528,0x4E2D,0x306E,0x30D7,0x30ED,0x30D0,0x30A4,0x30C0))
    $scrollHow = if ($null -ne $providerEl) { Scroll-IntoView $providerEl.El } else { 'notfound' }
    Start-Sleep -Milliseconds 800
    try { Save-FullScreenshot (Shot 'task21-a4-face-settings.png') } catch {}
    try { $null = Dump-UIA 'a-face-settings' } catch {}
    $allNames = Get-AllNames
    $providerLines = @($allNames | Where-Object { ($_ -match 'provider') -or $_.Contains((JP @(0x30D7,0x30ED,0x30D0,0x30A4,0x30C0))) })
    $crossChar = [char]0x2717
    $attemptPat = '^' + $crossChar + '\s*(cpu|cuda|directml|coreml|auto)\s*:'
    $attemptFails = @($allNames | Where-Object { $_.TrimStart() -match $attemptPat })
    $crossLines = @($allNames | Where-Object { $_.Contains([string]$crossChar) })
    $note += "legA face providerText=[$providerText] scroll=$scrollHow providerLines=[$(($providerLines | Select-Object -First 8) -join ' | ')] failedAttempts=[$(($attemptFails | Select-Object -First 5) -join ' | ')] crossLines=[$(($crossLines | Select-Object -First 8) -join ' | ')] ortDllsBesideExe=$(@((Test-Path (Join-Path $PayloadDir 'onnxruntime.dll')), (Test-Path (Join-Path $PayloadDir 'onnxruntime_providers_shared.dll'))) -join '|')"
    $gateFace = ($null -ne $providerText) -and ($attemptFails.Count -eq 0)
    $gFace = if ($gateFace) { 'PASS' } else { 'FAIL' }
    Log-Gate 'a-face-provider-prescan-info' $gFace "PRE-SCAN info only: settings face section provider text=[$providerText] (waited 60s; scrolled=$scrollHow); failed-provider attempt lines=$($attemptFails.Count) [$(($attemptFails | Select-Object -First 3) -join '|')]; ORT DLLs beside payload exe present=$(Test-Path (Join-Path $PayloadDir 'onnxruntime.dll'))/$(Test-Path (Join-Path $PayloadDir 'onnxruntime_providers_shared.dll')); ORT provider RESOLUTION explicitly uncovered (no scan run, no model packs placed — effective provider never resolved); all cross-mark lines recorded in notes; screenshot task21-a4-face-settings.png dump-a-face-settings.txt"
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "home button not invoked after face check (leg a)" }
    Start-Sleep -Milliseconds 1000

    $null = Clean-Close 'leg-a'
    $jAfterA = Read-PayloadSettings
    $appDataShaAfterA = (Get-FileHash $AppDataSettings -Algorithm SHA256).Hash
    $note += "legA afterClose payloadSettings dark=$(try{$jAfterA.buttonSettings.darkMode.toggled}catch{'?'}) currentVhaFile=[$(try{$jAfterA.appState.currentVhaFile}catch{'?'})] hubName=[$(try{$jAfterA.appState.hubName}catch{'?'})] appDataShaAfterA=$appDataShaAfterA unchanged=$($appDataShaAfterA -eq $appDataShaBefore) sidecarExists=$(Test-Path $Sidecar) sidecar=$(if (Test-Path $Sidecar) { Get-Content $Sidecar -Raw } else { 'absent' })"
    $gateLocality = $gateDarkLive -and ([bool]$jAfterA.buttonSettings.darkMode.toggled -eq $targetDark) -and ($appDataShaAfterA -eq $appDataShaBefore)
    $gLocality = if ($gateLocality) { 'PASS' } else { 'FAIL' }
    Log-Gate 'a-settings-locality' $gLocality "payload settings.json copy carries the UI change after clean close (dark=$($jAfterA.buttonSettings.darkMode.toggled) target=$targetDark; currentVhaFile=[$($jAfterA.appState.currentVhaFile)]); APPDATA settings SHA unchanged after leg a=$($appDataShaAfterA -eq $appDataShaBefore) ($appDataShaAfterA vs $appDataShaBefore); detection was by portable marker+seeded settings beside exe with PORTABLE_EXECUTABLE_DIR unset"
    $coreGates['a-settings-locality'] = if ($gateLocality) { 'PASS' } else { 'FAIL' }
    $coreGates['a-wizard-thumbnails'] = if ($gateWizard) { 'PASS' } else { 'FAIL' }
    $coreGates['a-face-provider-prescan-info'] = if ($gateFace) { 'PASS' } else { 'FAIL' }
    $proc = $null

    # ---- Hub B fixture (built while no app runs) ----
    $rawA = [System.IO.File]::ReadAllText($HubAPath)
    $rawB = $rawA -replace ('"hubName":"' + [regex]::Escape($HubAName) + '"'), ('"hubName":"' + $HubBName + '"')
    if ($rawB -eq $rawA) { throw "hub B clone: hubName replacement did not match in hub A raw text" }
    [System.IO.File]::WriteAllText($HubBPath, $rawB, $utf8NoBom)
    if (Test-Path $AssetB) { Remove-Item $AssetB -Recurse -Force }
    Copy-Item $AssetA $AssetB -Recurse
    $hubBJson = (Read-JsonRetry $HubBPath 10).Json
    $dirPropsB = @($hubBJson.inputDirs.PSObject.Properties)
    $pB = if ($dirPropsB.Count -ge 1) { "$($dirPropsB[0].Value.path)" } else { '' }
    $inputBOk = ($dirPropsB.Count -eq 1) -and ($pB.TrimEnd('\') -eq $SrcDir.TrimEnd('\'))
    $note += "hubB hubName=$($hubBJson.hubName) images=$(@($hubBJson.images).Count) inputDirsCount=$($dirPropsB.Count) path0=[$pB] exact=$inputBOk assetB=$AssetB assetFiles=$(@(Get-ChildItem $AssetB -Recurse -File).Count)"
    if ($hubBJson.hubName -ne $HubBName -or -not $inputBOk) { throw "hub B fixture invalid (hubName/inputDirs)" }
    $settingsBeforeB = Read-PayloadSettings
    $note += "settingsBeforeLegB currentVhaFile=[$(try{$settingsBeforeB.appState.currentVhaFile}catch{'?'})] hubName=[$(try{$settingsBeforeB.appState.hubName}catch{'?'})] (argv hub B must override this pointer)"

    # ================= Leg (b): cold open =================
    $lb = Launch-Payload @('"' + $HubBPath + '"')
    $proc = $lb.Proc
    $openB = Wait-HubPointer $HubBPath ($HubBName + '.vha2') 90
    $gridB = Wait-GridOf 1 30
    $statusASeen = Test-TextPresent (Get-Root) ($HubAName + '.vha2')
    try { Save-FullScreenshot (Shot 'task21-b1-cold-open.png') } catch {}
    try { $null = Dump-UIA 'b-cold-open' } catch {}
    $jAfterB = Read-PayloadSettings
    $note += "legB pointerOk=$($openB.PointerOk) pointerNow=[$($openB.PointerNow)] transientStatus=[$($openB.Transient)] grid=[$gridB] statusASeen=[$statusASeen] currentVhaFile=[$(try{$jAfterB.appState.currentVhaFile}catch{'?'})]"
    $gateCold = $openB.PointerOk -and ($null -ne $gridB) -and ($null -eq $statusASeen)
    $gCold = if ($gateCold) { 'PASS' } else { 'FAIL' }
    Log-Gate 'b-cold-open' $gCold "argv hub B opened on cold launch: settings hub pointer (save-on-change at open) == B is $($openB.PointerOk) now=[$($openB.PointerNow)] (was A [$($settingsBeforeB.appState.currentVhaFile)]); grid=[$gridB]; transient hub-opened status seen=[$($openB.Transient)] (recorded only; later status updates overwrite it); hub A file name anywhere in UI=$($null -ne $statusASeen) (must be False); screenshot task21-b1-cold-open.png dump-b-cold-open.txt"
    $coreGates['b-cold-open'] = if ($gateCold) { 'PASS' } else { 'FAIL' }

    # ================= Leg (c): single instance =================
    $firstPid = $proc.Id
    $countBefore = @(Get-PayloadProcCount)
    $note += "legC firstPid=$firstPid payloadProcCountBefore=$($countBefore.Count)"
    # Second launch WITH hub A argv.
    $p2 = Start-Process -FilePath $PayloadExe -ArgumentList ('"' + $HubAPath + '"') -PassThru
    $p2ExitDetail = "pid=$($p2.Id)"
    $p2Exited = Wait-Exited $p2 20
    $p2Code = try { $p2.ExitCode } catch { '+' }
    $p2ExitDetail += " exited=$p2Exited exitCode=$p2Code"
    try { $proc.Refresh() } catch {}
    $firstAlive1 = (-not $proc.HasExited)
    $openC = Wait-HubPointer $HubAPath ($HubAName + '.vha2') 60
    $gridC = Wait-GridOf 1 30
    try { Save-FullScreenshot (Shot 'task21-c1-forwarded-hubA.png') } catch {}
    try { $null = Dump-UIA 'c-forwarded' } catch {}
    $countMid = @(Get-PayloadProcCount)
    $note += "legC dupWithArg $p2ExitDetail firstAlive=$firstAlive1 pointerOk=$($openC.PointerOk) pointerNow=[$($openC.PointerNow)] transientStatus=[$($openC.Transient)] grid=[$gridC] payloadProcCountMid=$($countMid.Count)"
    # Second launch with NO argument.
    $p3 = Start-Process -FilePath $PayloadExe -PassThru
    $p3Exited = Wait-Exited $p3 20
    $p3Code = try { $p3.ExitCode } catch { '+' }
    Start-Sleep -Milliseconds 800
    try { $proc.Refresh() } catch {}
    $firstAlive2 = (-not $proc.HasExited)
    $pointerStillA = (Read-PointerNow) -eq $HubAPath
    $countAfter = @(Get-PayloadProcCount)
    $note += "legC dupNoArg pid=$($p3.Id) exited=$p3Exited exitCode=$p3Code firstAlive=$firstAlive2 pointerStillA=$pointerStillA payloadProcCountAfter=$($countAfter.Count)"
    try { Save-FullScreenshot (Shot 'task21-c2-after-noarg-dup.png') } catch {}
    $gateSingle = $p2Exited -and ($p2Code -eq 0) -and $firstAlive1 -and $openC.PointerOk -and ($null -ne $gridC) -and $p3Exited -and ($p3Code -eq 0) -and $firstAlive2 -and $pointerStillA -and ($countBefore.Count -eq 1) -and ($countMid.Count -eq 1) -and ($countAfter.Count -eq 1)
    $gSingle = if ($gateSingle) { 'PASS' } else { 'FAIL' }
    Log-Gate 'c-single-instance' $gSingle "dup launch with hub A argv: $p2ExitDetail, first (pid $firstPid) alive=$firstAlive1 and opened A in the FIRST process (settings hub pointer == A is $($openC.PointerOk) now=[$($openC.PointerNow)]; transient status=[$($openC.Transient)]; grid=[$gridC]); dup launch no-arg: exited=$p3Exited exitCode=$p3Code firstAlive=$firstAlive2 settingsPointerStillA=$pointerStillA; payload process count 1 throughout ($($countBefore.Count)/$($countMid.Count)/$($countAfter.Count)); screenshots task21-c1-forwarded-hubA.png task21-c2-after-noarg-dup.png dump-c-forwarded.txt"
    $coreGates['c-single-instance'] = if ($gateSingle) { 'PASS' } else { 'FAIL' }
    $null = Clean-Close 'leg-c'
    $proc = $null

    # ================= Leg (d): window state =================
    $note += "legD sidecarBeforeLaunch exists=$(Test-Path $Sidecar) content=$(if (Test-Path $Sidecar) { Get-Content $Sidecar -Raw } else { 'absent' })"
    $ld = Launch-Payload @()
    $proc = $ld.Proc
    $rLaunch = Wait-RectStable 12
    $note += "legD rectLaunch=$(Rect-Str $rLaunch) zoomed=$([Win32T21]::IsZoomed($script:Hwnd))"
    try { Save-FullScreenshot (Shot 'task21-d0-launch.png') } catch {}
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $tx = $vs.X + 140; $ty = $vs.Y + 100
    $tw = [Math]::Min(1280, $vs.Width - 280); $th = [Math]::Min(800, $vs.Height - 200)
    if ($tw -lt 900 -or $th -lt 600) { throw "virtual screen too small for window-state target: $($vs.Width)x$($vs.Height)" }
    if ([Win32T21]::IsZoomed($script:Hwnd)) {
        [void][Win32T21]::ShowWindow($script:Hwnd, 9)
        $note += "legD was zoomed; sent SW_RESTORE"
        Start-Sleep -Milliseconds 1000
    }
    [void][Win32T21]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 300
    $setOk = [Win32T21]::SetWindowPos($script:Hwnd, [IntPtr]::Zero, $tx, $ty, $tw, $th, 0x0044)
    Start-Sleep -Milliseconds 1500
    $rMove = Get-WindowRectSafe
    $clientMove = Get-ClientSizeStr
    $clientMoveScr = Get-ClientScreenRectObj
    $note += "legD SetWindowPos target=$tx,$ty ${tw}x${th} ok=$setOk rectAfterMove=$(Rect-Str $rMove) clientAfterMove=$clientMove clientScreenAfterMove=$($clientMoveScr.Left),$($clientMoveScr.Top)-$($clientMoveScr.Right),$($clientMoveScr.Bottom) zoomed=$([Win32T21]::IsZoomed($script:Hwnd))"
    try { Save-FullScreenshot (Shot 'task21-d1-moved.png') } catch {}
    $null = Clean-Close 'leg-d1'
    $proc = $null
    $sidecarJson = $null
    if (Test-Path $Sidecar) { $sidecarJson = (Read-JsonRetry $Sidecar 10).Json }
    $note += "legD sidecarAfterClose=$(if ($null -ne $sidecarJson) { $sidecarJson | ConvertTo-Json -Compress } else { 'absent/unreadable' })"
    $ld2 = Launch-Payload @()
    $proc = $ld2.Proc
    $rBack = Wait-RectStable 12
    $clientBack = Get-ClientSizeStr
    $clientBackScr = Get-ClientScreenRectObj
    $note += "legD rectRestored=$(Rect-Str $rBack) clientRestored=$clientBack clientScreenRestored=$($clientBackScr.Left),$($clientBackScr.Top)-$($clientBackScr.Right),$($clientBackScr.Bottom) zoomed=$([Win32T21]::IsZoomed($script:Hwnd))"
    try { Save-FullScreenshot (Shot 'task21-d2-restored.png') } catch {}
    $d1 = Rect-Diffs $rBack $rMove; $dc1 = Rect-Diffs $clientBackScr $clientMoveScr
    $trip1Ok = ($d1.L -le 4) -and ($d1.T -le 4) -and ($d1.R -le 4) -and ($d1.B -le 4) -and ($dc1.L -le 4) -and ($dc1.T -le 4) -and ($dc1.R -le 4) -and ($dc1.B -le 4) -and ($null -ne $sidecarJson)
    $note += "legD trip1 outerDiffs L=$($d1.L) T=$($d1.T) R=$($d1.R) B=$($d1.B) clientDiffs L=$($dc1.L) T=$($dc1.T) R=$($dc1.R) B=$($dc1.B) ok=$trip1Ok"
    # Trip 2 (untouched): close without moving, relaunch, compare
    # outer+client vs the trip-1 restored values.
    $null = Clean-Close 'leg-d2'
    $proc = $null
    $note += "legD trip2 sidecar=$(if (Test-Path $Sidecar) { Get-Content $Sidecar -Raw } else { 'absent' })"
    $ld4 = Launch-Payload @()
    $proc = $ld4.Proc
    $rTrip2 = Wait-RectStable 12
    $clientTrip2Scr = Get-ClientScreenRectObj
    $zoomTrip2 = [Win32T21]::IsZoomed($script:Hwnd)
    $note += "legD trip2 rect=$(Rect-Str $rTrip2) clientScreen=$($clientTrip2Scr.Left),$($clientTrip2Scr.Top)-$($clientTrip2Scr.Right),$($clientTrip2Scr.Bottom) zoomed=$zoomTrip2"
    try { Save-FullScreenshot (Shot 'task21-d2b-trip2-restored.png') } catch {}
    $d2 = Rect-Diffs $rTrip2 $rBack; $dc2 = Rect-Diffs $clientTrip2Scr $clientBackScr
    $trip2Ok = ($d2.L -le 4) -and ($d2.T -le 4) -and ($d2.R -le 4) -and ($d2.B -le 4) -and ($dc2.L -le 4) -and ($dc2.T -le 4) -and ($dc2.R -le 4) -and ($dc2.B -le 4) -and (-not $zoomTrip2)
    $note += "legD trip2 outerDiffs L=$($d2.L) T=$($d2.T) R=$($d2.R) B=$($d2.B) clientDiffs L=$($dc2.L) T=$($dc2.T) R=$($dc2.R) B=$($dc2.B) ok=$trip2Ok"
    # Trip 3 (untouched): same again vs trip-2 restored values.
    $null = Clean-Close 'leg-d3'
    $proc = $null
    $note += "legD trip3 sidecar=$(if (Test-Path $Sidecar) { Get-Content $Sidecar -Raw } else { 'absent' })"
    $ld5 = Launch-Payload @()
    $proc = $ld5.Proc
    $rTrip3 = Wait-RectStable 12
    $clientTrip3Scr = Get-ClientScreenRectObj
    $zoomTrip3 = [Win32T21]::IsZoomed($script:Hwnd)
    $note += "legD trip3 rect=$(Rect-Str $rTrip3) clientScreen=$($clientTrip3Scr.Left),$($clientTrip3Scr.Top)-$($clientTrip3Scr.Right),$($clientTrip3Scr.Bottom) zoomed=$zoomTrip3"
    try { Save-FullScreenshot (Shot 'task21-d2c-trip3-restored.png') } catch {}
    $d3 = Rect-Diffs $rTrip3 $rTrip2; $dc3 = Rect-Diffs $clientTrip3Scr $clientTrip2Scr
    $trip3Ok = ($d3.L -le 4) -and ($d3.T -le 4) -and ($d3.R -le 4) -and ($d3.B -le 4) -and ($dc3.L -le 4) -and ($dc3.T -le 4) -and ($dc3.R -le 4) -and ($dc3.B -le 4) -and (-not $zoomTrip3)
    $note += "legD trip3 outerDiffs L=$($d3.L) T=$($d3.T) R=$($d3.R) B=$($d3.B) clientDiffs L=$($dc3.L) T=$($dc3.T) R=$($dc3.R) B=$($dc3.B) ok=$trip3Ok"
    $gateWindow = $trip1Ok -and $trip2Ok -and $trip3Ok
    $gWindow = if ($gateWindow) { 'PASS' } else { 'FAIL' }
    Log-Gate 'd-window-state' $gWindow "trip1 SetWindowPos to $tx,$ty ${tw}x${th} -> rectAfterMove=$(Rect-Str $rMove) clientAfterMove=$clientMove clientScreenAfterMove=$($clientMoveScr.Left),$($clientMoveScr.Top)-$($clientMoveScr.Right),$($clientMoveScr.Bottom); clean close persisted sidecar=$(if ($null -ne $sidecarJson) { $sidecarJson | ConvertTo-Json -Compress } else { 'ABSENT' }); relaunch rect=$(Rect-Str $rBack) clientRestored=$clientBack clientScreenRestored=$($clientBackScr.Left),$($clientBackScr.Top)-$($clientBackScr.Right),$($clientBackScr.Bottom); trip1 outerDiffs L=$($d1.L) T=$($d1.T) R=$($d1.R) B=$($d1.B) clientDiffs L=$($dc1.L) T=$($dc1.T) R=$($dc1.R) B=$($dc1.B); trip2 untouched outerDiffs L=$($d2.L) T=$($d2.T) R=$($d2.R) B=$($d2.B) clientDiffs L=$($dc2.L) T=$($dc2.T) R=$($dc2.R) B=$($dc2.B) zoomed=$zoomTrip2; trip3 untouched outerDiffs L=$($d3.L) T=$($d3.T) R=$($d3.R) B=$($d3.B) clientDiffs L=$($dc3.L) T=$($dc3.T) R=$($dc3.R) B=$($dc3.B) zoomed=$zoomTrip3; all-edge tolerance 4px (outer AND client screen rects); rectLaunch was $(Rect-Str $rLaunch); screenshots task21-d1-moved.png task21-d2-restored.png task21-d2b-trip2-restored.png task21-d2c-trip3-restored.png"
    $coreGates['d-window-state'] = if ($gateWindow) { 'PASS' } else { 'FAIL' }

    # Maximized round-trip (core gate since the fix wave):
    # IsZoomed before/after plus outer AND client edges ≤4px.
    $obsMaxDetail = ''
    try {
        [void][Win32T21]::ShowWindow($script:Hwnd, 3)
        Start-Sleep -Milliseconds 1500
        $rMax = Get-WindowRectSafe
        $clientMaxScr = Get-ClientScreenRectObj
        $zoom1 = [Win32T21]::IsZoomed($script:Hwnd)
        $obsMaxDetail += "maximized rect=$(Rect-Str $rMax) clientScreen=$($clientMaxScr.Left),$($clientMaxScr.Top)-$($clientMaxScr.Right),$($clientMaxScr.Bottom) zoomed=$zoom1; "
        $null = Clean-Close 'leg-d-max1'
        $proc = $null
        $note += "legD-max sidecar=$(if (Test-Path $Sidecar) { Get-Content $Sidecar -Raw } else { 'absent' })"
        $ld3 = Launch-Payload @()
        $proc = $ld3.Proc
        $rMax2 = Wait-RectStable 12
        $clientMax2Scr = Get-ClientScreenRectObj
        $zoom2 = [Win32T21]::IsZoomed($script:Hwnd)
        $dm = Rect-Diffs $rMax2 $rMax; $dcm = Rect-Diffs $clientMax2Scr $clientMaxScr
        $obsMaxDetail += "relaunched rect=$(Rect-Str $rMax2) clientScreen=$($clientMax2Scr.Left),$($clientMax2Scr.Top)-$($clientMax2Scr.Right),$($clientMax2Scr.Bottom) zoomed=$zoom2 outerDiffs L=$($dm.L) T=$($dm.T) R=$($dm.R) B=$($dm.B) clientDiffs L=$($dcm.L) T=$($dcm.T) R=$($dcm.R) B=$($dcm.B)"
        $obsMax = $zoom1 -and $zoom2 -and ($dm.L -le 4) -and ($dm.T -le 4) -and ($dm.R -le 4) -and ($dm.B -le 4) -and ($dcm.L -le 4) -and ($dcm.T -le 4) -and ($dcm.R -le 4) -and ($dcm.B -le 4)
        $gObsMax = if ($obsMax) { 'PASS' } else { 'FAIL' }
        Log-Gate 'd-window-maximized' $gObsMax $obsMaxDetail
        $coreGates['d-window-maximized'] = $gObsMax
        try { Save-FullScreenshot (Shot 'task21-d3-max-restored.png') } catch {}
        $null = Clean-Close 'leg-d-max2'
        $proc = $null
    } catch {
        Log-Gate 'd-window-maximized' 'FAIL' "$obsMaxDetail exception=$($_)"
        $coreGates['d-window-maximized'] = 'FAIL'
        # Leave no process behind if the failure left one running.
        if ($null -ne $script:CurProc) {
            try { $script:CurProc.Refresh(); if (-not $script:CurProc.HasExited) { Stop-Process -Id $script:CurProc.Id -Force -ErrorAction SilentlyContinue; $note += "legD-max cleanup kill pid=$($script:CurProc.Id) (non-clean, after obs failure)" } } catch {}
            $script:CurProc = $null; $script:Hwnd = [IntPtr]::Zero; $proc = $null
        }
    }

    # ================= Leg (e): installer =================
    $nsiPath = Join-Path $AppDir 'packaging\VideoHubApp.nsi'
    $nsiRaw = if (Test-Path $nsiPath) { [System.IO.File]::ReadAllText($nsiPath) } else { '' }
    $makensisPresent = ($null -ne $makensisCmd) -or (@($makensisCommon).Count -gt 0)
    if ($makensisPresent) {
        $gateInstaller = 'FAIL'
        $instDetail = ''
        try {
            $setupExe = Join-Path $AppDir 'dist\VideoHubApp3-Setup.exe'
            $mk = if ($makensisCmd) { $makensisCmd.Source } else { @($makensisCommon)[0] }
            & $mk $nsiPath
            $instDetail += "makensis exit=$LASTEXITCODE; "
            if ($LASTEXITCODE -ne 0 -or -not (Test-Path $setupExe)) { throw "makensis build failed (see detail)" }
            $instTarget = Join-Path $WorkDir 'install-target'
            $instP = Start-Process -FilePath $setupExe -ArgumentList '/S', "/D=$instTarget" -PassThru
            $instExited = Wait-Exited $instP 120
            $instDetail += "silent install exited=$instExited code=$(try{$instP.ExitCode}catch{'+'}); "
            $missingInst = @($PayloadFiles | Where-Object { -not (Test-Path (Join-Path $instTarget $_)) })
            $regOpen = $null
            try { $regOpen = (Get-ItemProperty 'HKCU:\Software\Classes\VideoHubApp3.vha2\shell\open\command' -ErrorAction Stop).'(default)' } catch {}
            $instDetail += "missingAfterInstall=[$(($missingInst) -join '|')] progidOpenCmd=[$regOpen]; "
            if ($missingInst.Count -gt 0 -or $null -eq $regOpen) { throw "post-install assertions failed" }
            $uninst = Join-Path $instTarget 'uninstall.exe'
            $unP = Start-Process -FilePath $uninst -ArgumentList '/S' -PassThru
            $unExited = Wait-Exited $unP 120
            $gonePoll = Poll-FileCond 30 { -not (Test-Path $instTarget) }
            $regGone = -not (Test-Path 'HKCU:\Software\Classes\VideoHubApp3.vha2')
            $instDetail += "uninstall exited=$unExited dirGone=$gonePoll progidGone=$regGone"
            if ($unExited -and $gonePoll -and $regGone) {
                $gateInstaller = 'PASS'
                Log-Gate 'e-installer' 'PASS' "makensis present ($mk); built setup, silent-installed to temp target, 5 payload files present, ProgID open command=[$regOpen], silent uninstall removed dir+registration. $instDetail"
            } else {
                Log-Gate 'e-installer' 'FAIL' "installer leg incomplete: $instDetail"
            }
        } catch {
            $instDetail += "exception=$($_)"
            Log-Gate 'e-installer' 'FAIL' "installer leg failed: $instDetail"
        }
        $coreGates['e-installer'] = $gateInstaller
    } else {
        # SKIP-ENV: inspection only (no install exercised). Literal
        # substring asserts against the .nsi text (registry-form
        # assertions only -- nothing is installed or registered).
        # Needles are hoisted into variables first: literals with
        # embedded double quotes inside "$(...)" interpolation in a
        # double-quoted string do not evaluate as written (proven
        # by diag runs: same literal True standalone, False inline).
        $ndPayloadDir = '..\dist\payload'
        $ndProgIdDef = 'PROGID "VideoHubApp3.vha2"'
        $ndExt = 'Software\Classes\.vha2" "" "${PROGID}"'
        $ndOpenKey = '\shell\open\command'
        $ndOpenArg = '"%1"'
        $ndIcon = '\DefaultIcon" "" ''"$INSTDIR\${APP_EXE}",0'''
        $ndUnExt = 'DeleteRegKey HKCU "Software\Classes\.vha2"'
        $ndUnProg = 'DeleteRegKey HKCU "Software\Classes\${PROGID}"'
        $ndUnFile = 'Delete "$INSTDIR\vha-desktop.exe"'
        $ndUnDir = 'RMDir /r "$INSTDIR"'
        $checks = @()
        $checks += "PAYLOAD_DIR-dist-payload=$($nsiRaw.Contains($ndPayloadDir))"
        foreach ($f in $PayloadFiles) {
            $ndFile = 'File "${PAYLOAD_DIR}\' + $f + '"'
            $checks += "File-$f=$($nsiRaw.Contains($ndFile))"
        }
        $checks += "PROGID-define=$($nsiRaw.Contains($ndProgIdDef))"
        $checks += "ext-to-ProgID=$($nsiRaw.Contains($ndExt))"
        $checks += "openCmd-key=$($nsiRaw.Contains($ndOpenKey))"
        $checks += "openCmd-argv1=$($nsiRaw.Contains($ndOpenArg))"
        $checks += "defaultIcon=$($nsiRaw.Contains($ndIcon))"
        $checks += "uninstall-reg-ext=$($nsiRaw.Contains($ndUnExt))"
        $checks += "uninstall-reg-progid=$($nsiRaw.Contains($ndUnProg))"
        $checks += "uninstall-files=$(($nsiRaw.Contains($ndUnFile)) -and ($nsiRaw.Contains($ndUnDir)))"
        $inspOk = ($checks | Where-Object { $_ -notmatch '=True$' }).Count -eq 0
        $regStill = Test-Path 'HKCU:\Software\Classes\.vha2'
        $note += "legE inspection: $(($checks) -join '; ') registryVha2Present=$regStill (pre=$regPre)"
        $gateE = if ($inspOk) { 'PASS' } else { 'FAIL' }
        Log-Gate 'e-installer-skip-env' $gateE "SKIP-ENV makensis absent on PATH and in common NSIS locations; NO install exercised. WAIVER (controller-recorded Phase 4 known gap): installer never exercised on this machine; NSIS script inspection-only. Script inspection of packaging/VideoHubApp.nsi: $(($checks) -join '; '); HKCU .vha2 registration present=$regStill (before=$regPre, untouched)"
        $coreGates['e-installer'] = $gateE
    }

    # ================= Final guards =================
    $leftProcs = @(Get-Process vha-desktop -ErrorAction SilentlyContinue)
    $vcHubShaAfter = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaAfter = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $appDataShaAfter = (Get-FileHash $AppDataSettings -Algorithm SHA256).Hash
    $spikeAfter = Assert-SpikeListing 'after'
    $spikeOk = $true
    foreach ($k in $spikeShaBefore.Keys) {
        $now = (Get-FileHash $k -Algorithm SHA256).Hash
        $note += "spikeSha-after path=$k sha=$now unchanged=$($now -eq $spikeShaBefore[$k])"
        if ($now -ne $spikeShaBefore[$k]) { $spikeOk = $false }
    }
    $note += "final vcHub=$vcHubShaAfter unchanged=$($vcHubShaAfter -eq $KnownHubSha) vcSettings=$vcSettingsShaAfter unchanged=$($vcSettingsShaAfter -eq $KnownSettingsSha) appData=$appDataShaAfter unchangedVsBefore=$($appDataShaAfter -eq $appDataShaBefore) appDataSidecarExists=$(Test-Path $AppDataSidecar) vhaProcsLeft=$($leftProcs.Count)"
    $gateGuards = ($vcHubShaAfter -eq $KnownHubSha) -and ($vcSettingsShaAfter -eq $KnownSettingsSha) -and ($appDataShaAfter -eq $appDataShaBefore) -and $spikeOk -and ($leftProcs.Count -eq 0) -and (-not (Test-Path $AppDataSidecar))
    $gGuards = if ($gateGuards) { 'PASS' } else { 'FAIL' }
    Log-Gate 'guards-final' $gGuards "guarded hub SHA=$vcHubShaAfter (known 2BBF...04B unchanged=$($vcHubShaAfter -eq $KnownHubSha)); guarded portable settings SHA=$vcSettingsShaAfter (49386FF0...24F unchanged=$($vcSettingsShaAfter -eq $KnownSettingsSha)); APPDATA settings SHA unchanged=$($appDataShaAfter -eq $appDataShaBefore); APPDATA window-state.json created=$(Test-Path $AppDataSidecar) (must be False); spike listing/SHAs unchanged=$spikeOk; vha-desktop processes left=$($leftProcs.Count)"
    $coreGates['guards-final'] = if ($gateGuards) { 'PASS' } else { 'FAIL' }

    $corePass = $true
    foreach ($k in $coreGates.Keys) { if ($coreGates[$k] -ne 'PASS') { $corePass = $false } }
    $pass = $corePass -and ($coreGates.Count -ge 8)
    $note += "coreGates=$(($coreGates.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join '; ')"
} catch {
    $note += "EXCEPTION: $_"
    $note += "stack: $($_.ScriptStackTrace)"
    $pass = $false
} finally {
    if ($null -ne $script:CurProc) {
        try {
            $script:CurProc.Refresh()
            if (-not $script:CurProc.HasExited) {
                $note += "cleanup: killing pid $($script:CurProc.Id) (leftover after exception; NOT a clean close)"
                Stop-Process -Id $script:CurProc.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
        $script:CurProc = $null
    }
    try {
        foreach ($lp in @(Get-PayloadProcCount)) {
            $note += "cleanup: killing leftover payload pid $($lp.ProcessId) (finally; NOT a clean close)"
            Stop-Process -Id $lp.ProcessId -Force -ErrorAction SilentlyContinue
        }
    } catch {}
    if ($prevPortableSet) { $env:PORTABLE_EXECUTABLE_DIR = $prevPortable } else { Remove-Item Env:\PORTABLE_EXECUTABLE_DIR -ErrorAction SilentlyContinue }
    $lines = @()
    $lines += "# task21 distribution verification $(Get-Date -Format o)"
    $lines += $note
    $lines += ($gateResults | Where-Object { $_ -match '^gate=' })
    $lines += "SUMMARY pass=$pass coreGates=$(($coreGates.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join '; ')"
    $lines | Set-Content -Path $ResultsJsonl -Encoding UTF8
    Write-Output "results=$ResultsJsonl"
}
Write-Output ($note -join "`n")
Write-Output "SUMMARY pass=$pass"
if ($pass) { exit 0 } else { exit 1 }
