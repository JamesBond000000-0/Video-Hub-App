# Task 20 (Phase 3 slice 12): GUI verification of Filmstrip-row
# hover scrub (pan + frame aspect), Ctrl+Shift+click defaultScreen
# (disk proof with script-measured row width vs the 1000px
# fallback hypothesis), and the openAtTimestamp preferred-player
# seek (VLC launch on the designated COPY with the toggle ON in
# the settings COPY, then OFF toggled in the settings UI/COPY),
# plus Thumbnail regression, on throwaway fixture COPIES.
#
# Fixture: a wizard-created hub from COPIES of the two designated
# dioxus-spike-videos mp4s placed FLAT in a fresh temp source dir.
# The spike folder itself is only LISTED and READ (copied);
# listing (exactly 2 mp4s + 0 jpg) and per-file SHA-256 asserted
# before/after. The app runs against a fresh temp portable
# settings COPY via PORTABLE_EXECUTABLE_DIR. That COPY (only) is
# seeded before launch: appState.preferredVideoPlayer = located
# vlc.exe path, buttonSettings.openAtTimestamp.toggled = true,
# buttonSettings.hoverScrub.toggled = true (pan rendering on).
# If no vlc.exe is found the two seek legs record SKIP-ENV.
#
# Filmstrip constants (home.rs, Slice 12 + fix wave; read by
# script author):
#   strip div: width:100%; height:140px;
#     background-size:auto 140px;
#     background-position-x:{-clamp(frac,0,1)*max(0,totalW-containerW)}px
#     (totalW = screens * (140*16/9); FILM_ROW_H=185)
#   pan fraction = clamp(element_x / measured_row_width, 0, 1)
#     with FILM_ROW_FALLBACK_W = 1000px only as a transient
#     pre-measurement guard; the row width is remeasured
#     in-handler (mount/mouseenter/mousemove/clicks + resize
#     pushes) and every attempt is traced to VHA_FILM_TRACE.
#   thumb index = floor(frac * screens) clamped to screens-1.
# Aspect adjudication (Task 2 review Important, fix wave): the
# pre-fix screens*100% sizing stretched ONE source frame to
# container width (Task 3 run recorded FAIL: LEFT=1/RIGHT=0
# internal seams). Aspect-correct sizing (auto 140px, frame =
# 140*16/9 ~= 249 CSS px) shows several frames. Fix-wave gates
# are AND-tightened (review ruling): BOTH left and right (and
# midpoint) hovers need >=3 internal seams at ~frame spacing,
# endpoint seam positions consistent with first/last frame,
# endpoint crops matching the corresponding asset windows far
# better than the opposite-end windows, and left/mid/right
# pixel diffs all >=3%.
#
# Row-width measurement (script-side estimate of the app's
# measured denominator): strip left/right edges are pixel-scanned
# from a screenshot row through the strip centre (the caption
# title text is CENTRED under the strip, so UIA title X cannot
# anchor the left edge — run-1 lesson); wrapper border-box width
# ~= scanned strip content width + 10 CSS (padding 4+4, border
# 1+1). The Ctrl+Shift leg clicks at TWO distinguishing fracs
# (0.59 -> bin 5, 0.85 -> bin 8 at screens=10) so the
# measured-width and 1000px-fallback hypotheses predict
# different indices at both points (5 vs 6, 8 vs 9 at the
# measured ~1080 CSS width), records BOTH hypotheses against
# each disk value, and additionally requires the app-side
# VHA_FILM_TRACE log to show a measured width within 20 CSS px
# of the script estimate (resolution proven, not inferred).
#
# Journey (single launch; core gates PASS/FAIL honestly,
# infrastructure failures throw):
#   wizard hub (2 items, inputDirs asserted exactly the temp
#   source dir) -> Filmstrip via toolbar -> hover LEFT, MID and
#   RIGHT of item0's row (pixel diffs + crops + seam counts +
#   endpoint asset-window checks) -> Ctrl+Shift+click at TWO
#   fracs of the row (0.59, 0.85) => copy .vha2 defaultScreen
#   vs measured/fallback hypotheses + VHA_FILM_TRACE width
#   proof -> back to Thumbnail ->
#   seek ON: dblclick right side of tile0 => VLC window on the
#   designated COPY file (title and/or process command line
#   recorded incl. --start-time if readable), WM_CLOSE, disk
#   timesPlayed incremented -> Settings GUI: openAtTimestamp
#   checkbox OFF (persisted to the settings COPY, disk-verified)
#   -> back Home/Thumbnail -> seek OFF: dblclick still opens
#   VLC on the correct file -> Thumbnail regression -> clean X.
# Originals guarded: guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; path
# logged) SHA-256 2BBF4BD6...04B and its portable/settings.json
# 49386FF0...24F asserted before/after. Downloads\aniota never
# opened or scanned. Evidence -> task20-out/ (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnStats    = JP @(0x7D71,0x8A08)
$BtnBackHome = JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)
$BtnThumb    = JP @(0x30B5,0x30E0,0x30CD,0x30A4,0x30EB)
$BtnFilm     = JP @(0x30D5,0x30A3,0x30EB,0x30E0,0x30B9,0x30C8,0x30EA,0x30C3,0x30D7)
$DetailsHead = JP @(0x8A73,0x7D30)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$NeedleGrid2 = 'rendering 0..2 of 2'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$KnownSettingsSha = '49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F'
$SpikeDir    = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubName     = 'dioxus task20 hub'
# home.rs Slice-12 constants (see header).
$FILM_IMG_H = 140.0
$FILM_FALLBACK_W = 1000.0
$TILE_W = 240.0

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task20-out'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-task20-src'
$HubOut   = Join-Path $env:TEMP 'opencode\dioxus-task20-hub-out'
$HubPath  = Join-Path $HubOut "$HubName.vha2"
$AssetDir = Join-Path $HubOut "vha-$HubName"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task20-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task20-seek-scrub-results.jsonl'
$FilmTrace = Join-Path $OutDir 'film-trace.log'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT20 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T20 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT20 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, int wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetDpiForSystem();
}
"@

$script:Hwnd = [IntPtr]::Zero
$script:CurProc = $null
$script:PlayerHandles = @()
$script:DpiScale = 1.25
$script:VlcPath = $null
$script:DiskItems = @()
$script:ExpectedTitles = @()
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
    $r = New-Object RECT20
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T20]::GetWindowRect($script:Hwnd, [ref]$r) }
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
        if ([Win32T20]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T20]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T20]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-MoveStepped([int]$x1, [int]$y1, [int]$steps = 8) {
    # Stepped move so the webview receives a trail of mousemove
    # events ending at the target (hover-scrub Signal settles on
    # the target fraction; task19 hover precedent, hardened).
    Ensure-Foreground
    $cur = [System.Windows.Forms.Cursor]::Position
    for ($i = 1; $i -le $steps; $i++) {
        $x = [int]($cur.X + ($x1 - $cur.X) * $i / $steps)
        $y = [int]($cur.Y + ($y1 - $cur.Y) * $i / $steps)
        [void][Win32T20]::SetCursorPos($x, $y)
        Start-Sleep -Milliseconds 90
    }
    Start-Sleep -Milliseconds 250
    return "stepped-to=$x1,$y1 steps=$steps from=$($cur.X),$($cur.Y)"
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T20]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T20]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-DoubleClick([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T20]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [Win32T20]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 140
    [Win32T20]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [Win32T20]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-WheelAt([int]$x, [int]$y, [int]$notches) {
    Ensure-Foreground
    Mouse-Move $x $y
    Start-Sleep -Milliseconds 200
    for ($i = 0; $i -lt [Math]::Abs($notches); $i++) {
        $dwData = if ($notches -ge 0) { [uint32](65416 * 65536) } else { [uint32](120 * 65536) }
        [Win32T20]::mouse_event(0x0800, 0, 0, $dwData, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 150
    }
    Start-Sleep -Milliseconds 500
}
function Key-Down([byte]$vk) { [Win32T20]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T20]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Chord-Mouse-Click([int]$x, [int]$y) {
    # Ctrl+Shift held via keybd_event across a real mouse click
    # (task17/18 precedent).
    Ensure-Foreground
    Mouse-Move $x $y
    Start-Sleep -Milliseconds 600
    Key-Down 0x11
    Start-Sleep -Milliseconds 150
    Key-Down 0x10
    Start-Sleep -Milliseconds 150
    [Win32T20]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 120
    [Win32T20]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 200
    Key-Up 0x10
    Start-Sleep -Milliseconds 80
    Key-Up 0x11
    Start-Sleep -Milliseconds 600
    return "chordClick=$x,$y"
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
        if ($null -ne $dlg2) { [void][Win32T20]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
function Get-TopLevelWindows {
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $kids = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
    $list = @()
    foreach ($k in $kids) {
        try {
            $h = $k.Current.NativeWindowHandle
            if ($h -ne 0) { $list += [pscustomobject]@{ Handle = $h; Name = "$($k.Current.Name)"; Pid = $k.Current.ProcessId; ClassName = "$($k.Current.ClassName)" } }
        } catch {}
    }
    return $list
}
function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT20
    [void][Win32T20]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T20]::SetForegroundWindow($h)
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
    $visibleAtMax = [Win32T20]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T20]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T20]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
    }
    $wr = Get-WindowRectSafe
    $note += "launchMaximize visibleBefore=$visibleAtMax rect=$($wr.Left),$($wr.Top)-$($wr.Right),$($wr.Bottom)"
    # DPI scale (CSS -> physical px), task18 method.
    $dpiSys = -1; $dpiPng = -1; $dpiGfx = -1
    try { $dpiSys = [double][Win32T20]::GetDpiForSystem() } catch {}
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
function Get-DiskImageByHash([string]$hash) {
    $j = (Read-JsonRetry $HubPath 10).Json
    if ($null -eq $j) { return $null }
    foreach ($im in @($j.images)) { if ("$($im.hash)" -eq $hash) { return $im } }
    return $null
}
function Get-DiskDefaultScreen([string]$hash) {
    $im = Get-DiskImageByHash $hash
    if ($null -eq $im) { return @{ Present = $false; Value = $null; Raw = 'image-notfound' } }
    $prop = $im.PSObject.Properties['defaultScreen']
    if ($null -eq $prop) { return @{ Present = $false; Value = $null; Raw = 'absent' } }
    return @{ Present = $true; Value = [int]$prop.Value; Raw = "$($prop.Value)" }
}
function Get-DiskTimesPlayed([string]$hash) {
    $im = Get-DiskImageByHash $hash
    if ($null -eq $im) { return -1 }
    $prop = $im.PSObject.Properties['timesPlayed']
    if ($null -eq $prop) { return 0 }
    return [int]$prop.Value
}
function Get-HubTitle($img) {
    if ($img.cleanName) { return "$($img.cleanName)" }
    return "$($img.fileName)"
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
function Get-CopyPreferred {
    try {
        $j = Get-Content $TestSettings -Raw -Encoding UTF8 | ConvertFrom-Json
        $v = $null
        if ($j.appState) { $v = $j.appState.preferredVideoPlayer }
        if ($null -eq $v) { $v = $j.preferredVideoPlayer }
        return "$v"
    } catch { return $null }
}
function Find-Vlc {
    $cands = @()
    try {
        $cmd = Get-Command vlc.exe -ErrorAction SilentlyContinue
        if ($cmd -and $cmd.Source) { $cands += $cmd.Source }
    } catch {}
    try {
        $w = & where.exe vlc.exe 2>$null
        if ($w) { $cands += @($w | ForEach-Object { "$_".Trim() }) }
    } catch {}
    foreach ($base in @($env:ProgramFiles, ${env:ProgramFiles(x86)}, $env:LOCALAPPDATA)) {
        if ($base) { $cands += (Join-Path $base 'VideoLAN\VLC\vlc.exe') }
        if ($base) { $cands += (Join-Path $base 'Programs\VideoLAN\VLC\vlc.exe') }
    }
    try {
        $reg = Get-ItemProperty 'HKLM:\SOFTWARE\VideoLAN\VLC' -ErrorAction SilentlyContinue
        if ($reg -and $reg.InstallDir) { $cands += (Join-Path $reg.InstallDir 'vlc.exe') }
    } catch {}
    foreach ($c in $cands) {
        if ($c -and (Test-Path $c)) { return $c }
    }
    return $null
}
# ---- grid observation helpers ----
function Get-GridTotalNow {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            $n = $el.Current.Name
            if ($n -and $n -match '^rendering ') {
                if ($n -match 'of (\d+)') { return [int]$Matches[1] }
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
function Title-Matches([string]$actual, [string]$expected) {
    $a = $actual.TrimEnd([char]0x2026).Trim()
    $e = $expected.Trim()
    if ($a -eq $e) { return $true }
    if ($a.Length -ge 8 -and $e.StartsWith($a)) { return $true }
    if ($e.Length -ge 8 -and $a.StartsWith($e)) { return $true }
    return $false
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
function Get-FilmGeom {
    # Filmstrip titles are the <p> captions under each 140px strip;
    # strip divs/wrappers are absent from the AX tree (Full-view
    # precedent), so geometry is title-derived: strip bottom ~=
    # title top - 4px margin; strip left ~= title text X (wrapper
    # content left); wrapper left ~= titleX - 5 CSS (border+pad).
    $root = Get-Root
    $result = @{ Items = @(); Client = $null; Win = $null; DetailsHeadX = -1 }
    if ($null -eq $root) { return $result }
    $wrU = $root.Current.BoundingRectangle
    $result.Win = @{ X = [int]$wrU.X; Y = [int]$wrU.Y; W = [int]$wrU.Width; H = [int]$wrU.Height }
    $client = $null; $detailsHeadX = -1
    foreach ($el in (Get-AllElements $root)) {
        try {
            $ct = $el.Current.ControlType.ProgrammaticName
            $n = "$($el.Current.Name)"
            $r = $el.Current.BoundingRectangle
            if ($r.Width -le 0 -or $r.Height -le 0) { continue }
            if ($ct -eq 'ControlType.Document' -and $null -eq $client -and $r.Width -ge 800) {
                $client = @{ X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height }
            }
            if ($ct -eq 'ControlType.Text' -and $n -eq $DetailsHead -and $detailsHeadX -lt 0) {
                $detailsHeadX = [int]$r.X
            }
        } catch {}
    }
    if ($null -eq $client) { $client = $result.Win }
    $result.Client = $client
    $result.DetailsHeadX = $detailsHeadX
    $paneLimit = if ($detailsHeadX -ge 0) { $detailsHeadX } else { [int]($wrU.X + $wrU.Width * 0.80) }
    $byDisk = @{}
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
            $n = "$($el.Current.Name)"
            if (-not $n) { continue }
            $r = $el.Current.BoundingRectangle
            if ($r.Width -lt 40 -or $r.Height -lt 12 -or $r.Height -gt 90) { continue }
            $cx = $r.X + $r.Width / 2; $cy = $r.Y + $r.Height / 2
            if ($cx -ge $paneLimit -or $cy -le ($wrU.Y + 60)) { continue }
            foreach ($exp in $script:ExpectedTitles) {
                if (Title-Matches $n "$($exp.Title)") {
                    $cur = $byDisk[[int]$exp.DiskIndex]
                    if (($null -eq $cur) -or ($r.Y -lt $cur.TitleRect.Y)) {
                        $byDisk[[int]$exp.DiskIndex] = @{
                            DiskIndex = [int]$exp.DiskIndex; TitleName = $n
                            TitleRect = @{ X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height; Cx = [int]$cx; Cy = [int]$cy }
                            TitleEl = $el
                        }
                    }
                    break
                }
            }
        } catch {}
    }
    $result.Items = @($byDisk.Values | Sort-Object { $_.TitleRect.Y }, { $_.TitleRect.X })
    return $result
}
function Find-FilmItem($geom, [int]$diskIndex) {
    foreach ($it in @($geom.Items)) { if ([int]$it.DiskIndex -eq $diskIndex) { return $it } }
    return $null
}
function Get-StripEdgesFromShot([string]$shotPath, [int]$cy, [int]$xMin, [int]$xMax) {
    # Pixel-scan one row through the strip centre: strip content
    # edges are where a run of photographic (non-near-white)
    # pixels starts/ends. Border #ccc (channel-sum-from-white
    # 153) and white padding fall below the >200 threshold.
    $bmp = $null
    try {
        $bmp = [System.Drawing.Bitmap]::FromFile($shotPath)
        $y = [Math]::Max(0, [Math]::Min($bmp.Height - 1, $cy))
        $x0 = [Math]::Max(0, $xMin); $x1 = [Math]::Min($bmp.Width - 1, $xMax)
        $vals = @{}
        for ($x = $x0; $x -le $x1; $x++) {
            $p = $bmp.GetPixel($x, $y)
            $vals[$x] = ((255 - $p.R) + (255 - $p.G) + (255 - $p.B)) -gt 200
        }
        $left = -1; $right = -1
        for ($x = $x0; $x -le $x1 - 49; $x++) {
            $cnt = 0
            for ($k = 0; $k -lt 50; $k++) { if ($vals[$x + $k]) { $cnt += 1 } }
            if ($cnt -ge 35) { $left = $x; break }
        }
        for ($x = $x1; $x -ge $x0 + 49; $x--) {
            $cnt = 0
            for ($k = 0; $k -lt 50; $k++) { if ($vals[$x - $k]) { $cnt += 1 } }
            if ($cnt -ge 35) { $right = $x; break }
        }
        # Refine to the first/last photographic pixel inside the
        # detected runs (run windows otherwise bias edges outward
        # by up to ~49px; run-2 lesson).
        if ($left -ge 0) {
            for ($x = $left; $x -le [Math]::Min($x1, $left + 60); $x++) {
                if ($vals[$x]) { $left = $x; break }
            }
        }
        if ($right -ge 0) {
            for ($x = $right; $x -ge [Math]::Max($x0, $right - 60); $x--) {
                if ($vals[$x]) { $right = $x; break }
            }
        }
        return @{ Left = $left; Right = $right }
    } catch {
        return @{ Left = -1; Right = -1 }
    } finally {
        if ($bmp) { $bmp.Dispose() }
    }
}
function Get-FilmStripGeom($geomItem, $geom) {
    # Strip/wrapper geometry (physical px unless noted). Vertical
    # placement is title-derived (strip bottom ~= title top - 4px
    # margin); horizontal edges are pixel-scanned from a fresh
    # screenshot because the caption title is centred (run-1
    # title-X derivation was wrong by ~400px). Wrapper border-box
    # = scanned content + 10 CSS (padding 4+4, border 1+1).
    $scale = [double]$script:DpiScale
    $tr = $geomItem.TitleRect
    $stripTop = [int]($tr.Y - ($FILM_IMG_H + 6) * $scale)
    $stripH = [int]($FILM_IMG_H * $scale)
    $paneLeftEst = -1
    if ($geom.DetailsHeadX -ge 0) { $paneLeftEst = [int]($geom.DetailsHeadX - 11 * $scale) }
    elseif ($null -ne $geom.Win) { $paneLeftEst = [int]($geom.Win.X + $geom.Win.W * 0.72) }
    $winLeft = if ($null -ne $geom.Win) { [int]$geom.Win.X } else { 0 }
    $cyEst = [int]($stripTop + $stripH / 2)
    $scanSrc = 'title-derived-fallback'
    $stripLeft = [int]($tr.X - ($paneLeftEst - $tr.X) * 0)  # placeholder overwritten below
    $stripRight = -1
    try {
        $tmpScan = Join-Path $OutDir ("scan-" + [guid]::NewGuid().ToString('N') + ".png")
        Save-FullScreenshot $tmpScan
        $edges = Get-StripEdgesFromShot $tmpScan $cyEst ($winLeft + 5) ($paneLeftEst - 5)
        Remove-Item $tmpScan -Force -ErrorAction SilentlyContinue
        if ($edges.Left -ge 0 -and $edges.Right -gt $edges.Left + 100) {
            $stripLeft = [int]$edges.Left
            $stripRight = [int]$edges.Right
            $scanSrc = "screenshot-scan(cy=$cyEst)"
        }
    } catch {}
    if ($stripRight -lt 0) {
        # Fallback (scan failed): pane-derived right edge, title-X left.
        $stripLeft = [int]$tr.X
        $stripRight = [int]($paneLeftEst - 12 * $scale - 1 * $scale - 17 * $scale - 5 * $scale)
    }
    $wrapperLeft = [int]($stripLeft - 5 * $scale)
    $wrapperRightEst = [int]($stripRight + 5 * $scale)
    $rowWcss = [Math]::Round((($stripRight - $stripLeft) / $scale) + 10, 2)
    return @{
        StripLeft = $stripLeft; StripRight = $stripRight
        WrapperLeft = $wrapperLeft; WrapperRightEst = $wrapperRightEst
        StripTop = $stripTop; StripH = $stripH; RowWcssEst = $rowWcss
        PaneLeftEst = $paneLeftEst; Scale = $scale; ScanSrc = $scanSrc
        Region = @{ X = $stripLeft; Y = $stripTop; W = [int]($stripRight - $stripLeft + 1); H = $stripH }
    }
}
function Ensure-FilmItemVisible([int]$diskIndex) {
    $detail = @()
    for ($try = 0; $try -lt 10; $try++) {
        $geomE = Get-FilmGeom
        $giE = Find-FilmItem $geomE $diskIndex
        $cli = $geomE.Client
        if ($null -eq $giE -or $null -eq $cli) {
            $wrE = Get-WindowRectSafe
            Mouse-WheelAt ([int]($wrE.Left + 400)) ([int]($wrE.Bottom - 90)) 2
            $detail += "try$try notfound-wheelDown2"
            Start-Sleep -Milliseconds 600
            continue
        }
        $reqY = [int]$giE.TitleRect.Cy
        $topLim = [int]$cli.Y + 15; $botLim = [int]$cli.Y + $cli.H - 15
        # Strip centre sits ~76 CSS above the title centre; require
        # the strip centre in-client too (title check alone could
        # pass with the strip clipped at top for item0's row).
        $stripCy = [int]($reqY - 76 * [double]$script:DpiScale)
        if ($reqY -le $botLim -and $reqY -ge $topLim -and $stripCy -ge $topLim) {
            $detail += "visible try$try titleCy=$reqY stripCy=$stripCy clientY=$($cli.Y) clientH=$($cli.H)"
            return ($detail -join '|')
        }
        if ($try -eq 0) {
            $scE = Scroll-IntoView $giE.TitleEl
            $detail += "try$try scrollIntoView($scE) titleCy=$reqY stripCy=$stripCy"
            Start-Sleep -Milliseconds 800
            continue
        }
        $wrE = Get-WindowRectSafe
        $wheelX = [int]($wrE.Left + 400); $wheelY = [int]($wrE.Bottom - 90)
        if ($reqY -gt $botLim -or $stripCy -gt $botLim) {
            Mouse-WheelAt $wheelX $wheelY 2
            $detail += "try$try below titleCy=$reqY stripCy=$stripCy wheelDown2"
        } else {
            Mouse-WheelAt $wheelX $wheelY (-2)
            $detail += "try$try above titleCy=$reqY stripCy=$stripCy wheelUp2"
        }
        Start-Sleep -Milliseconds 600
    }
    return "NOTVISIBLE: $($detail -join '|')"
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
function Save-StripCrop([string]$path, $rect) {
    $tmp = Join-Path $OutDir ("crop-src-" + [guid]::NewGuid().ToString('N') + ".png")
    Save-FullScreenshot $tmp
    $bmp = [System.Drawing.Bitmap]::FromFile($tmp)
    try {
        $x0 = [Math]::Max(0, [int]$rect.X); $y0 = [Math]::Max(0, [int]$rect.Y)
        $w = [Math]::Min($bmp.Width - $x0, [int]$rect.W); $h = [Math]::Min($bmp.Height - $y0, [int]$rect.H)
        if ($w -le 0 -or $h -le 0) { return "crop-empty" }
        $zoom = New-Object System.Drawing.Bitmap ([int]($w * 2)), ([int]($h * 2))
        $g = [System.Drawing.Graphics]::FromImage($zoom)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
        $src = New-Object System.Drawing.Rectangle $x0, $y0, $w, $h
        $dst = New-Object System.Drawing.Rectangle 0, 0, ([int]($w * 2)), ([int]($h * 2))
        $g.DrawImage($bmp, $dst, $src, [System.Drawing.GraphicsUnit]::Pixel)
        $zoom.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $zoom.Dispose()
        return "crop=$path rect=$x0,$y0 ${w}x${h} zoom2x"
    } finally {
        $bmp.Dispose()
        Remove-Item $tmp -Force -ErrorAction SilentlyContinue
    }
}
function Get-SeamStats([string]$path, $rect) {
    # Sustained vertical frame seams inside a strip crop: per-column
    # mean (over y) of |pixel(x)-pixel(x-1)| channel-sum. A hard
    # frame cut produces a high score across the whole strip
    # height; aspect-correct frames (~249 CSS px ~= 311 physical
    # here) yield several such peaks, a single stretched frame
    # yields ~none. Greedy peaks: threshold 55, min spacing 24 CSS.
    $bmp = $null
    try {
        $bmp = [System.Drawing.Bitmap]::FromFile($path)
        $x0 = [Math]::Max(1, [int]$rect.X); $y0 = [Math]::Max(0, [int]$rect.Y)
        $x1 = [Math]::Min($bmp.Width - 1, [int]$rect.X + [int]$rect.W)
        $y1 = [Math]::Min($bmp.Height - 1, [int]$rect.Y + [int]$rect.H)
        if ($x1 -le $x0 -or $y1 -le $y0) { return @{ Count = -1; Detail = 'empty-rect'; RelXs = @() } }
        $scores = @{}
        $maxScore = 0.0
        for ($x = $x0; $x -le $x1; $x++) {
            $sum = 0; $n = 0
            for ($y = $y0; $y -lt $y1; $y += 2) {
                $pa = $bmp.GetPixel($x, $y); $pb = $bmp.GetPixel($x - 1, $y)
                $sum += [Math]::Abs($pa.R - $pb.R) + [Math]::Abs($pa.G - $pb.G) + [Math]::Abs($pa.B - $pb.B)
                $n += 1
            }
            $avg = if ($n -gt 0) { $sum / $n } else { 0 }
            $scores[$x] = $avg
            if ($avg -gt $maxScore) { $maxScore = $avg }
        }
        $minSpacing = [int](24 * [double]$script:DpiScale)
        # Exclude strip-edge columns: the container/border edges
        # at the region bounds score highest of all and are NOT
        # frame seams (run-2 false-PASS lesson). Internal peaks
        # only: aspect-correct frames seam every ~311 physical
        # px; a stretched single frame (or straddle) yields at
        # most one internal seam.
        $inset = [int](30 * [double]$script:DpiScale)
        $picked = @()
        $xsSorted = @($scores.Keys | Sort-Object { [double]$scores[$_] } -Descending)
        foreach ($x in $xsSorted) {
            if ([double]$scores[$x] -lt 55.0) { break }
            if ([int]$x -lt ($x0 + $inset) -or [int]$x -gt ($x1 - $inset)) { continue }
            $tooClose = $false
            foreach ($p in $picked) { if ([Math]::Abs([int]$p.X - [int]$x) -lt $minSpacing) { $tooClose = $true; break } }
            if (-not $tooClose) { $picked += [pscustomobject]@{ X = [int]$x; RelX = [int]$x - [int]$rect.X; Score = [Math]::Round([double]$scores[$x], 1) } }
            if ($picked.Count -ge 12) { break }
        }
        $pickedSorted = @($picked | Sort-Object RelX)
        $seamTxt = (@($pickedSorted) | ForEach-Object { "$($_.RelX):$($_.Score)" }) -join '|'
        return @{ Count = $picked.Count; Detail = "internalSeams=$($picked.Count) (relX:score) [$seamTxt] maxColScore=$([Math]::Round($maxScore,1)) threshold=55 spacingPhys=$minSpacing insetPhys=$inset stripWphys=$($x1-$x0)"; RelXs = @($pickedSorted | ForEach-Object { [int]$_.RelX }) }
    } catch {
        return @{ Count = -1; Detail = "seam-err=$($_)"; RelXs = @() }
    } finally {
        if ($bmp) { $bmp.Dispose() }
    }
}
function Get-AssetScaledBmp([string]$assetPath, [int]$targetH, [int]$targetW) {
    # Load the disk filmstrip composite and scale it to the
    # on-screen physical size (height = strip region height),
    # so screenshot windows can be diffed against asset windows
    # at matching pixel offsets. Returns $null on any failure.
    $src = $null; $dst = $null; $g = $null
    try {
        $src = [System.Drawing.Bitmap]::FromFile($assetPath)
        $dst = New-Object System.Drawing.Bitmap $targetW, $targetH
        $g = [System.Drawing.Graphics]::FromImage($dst)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
        $g.DrawImage($src, 0, 0, $targetW, $targetH)
        return $dst
    } catch {
        if ($dst) { $dst.Dispose() }
        return $null
    } finally {
        if ($g) { $g.Dispose() }
        if ($src) { $src.Dispose() }
    }
}
function Get-AssetWindowDiffPct([string]$shotPath, $rect, $assetBmp, [int]$offX) {
    # Sampled diff% between the screenshot strip region and the
    # asset window starting at physical offset $offX (asset is
    # pre-scaled to region height / total physical width).
    $shot = $null
    try {
        if ($null -eq $assetBmp) { return -1.0 }
        $shot = [System.Drawing.Bitmap]::FromFile($shotPath)
        $x0 = [Math]::Max(0, [int]$rect.X); $y0 = [Math]::Max(0, [int]$rect.Y)
        $w = [int]$rect.W; $h = [int]$rect.H
        # Clamp the window into the asset (run-1 lesson: max-travel
        # offset rounds 1px past the scaled asset width and the
        # old guard returned -1 for the LEFT wrong-end compare).
        if ($offX -lt 0) { $offX = 0 }
        if (($offX + $w) -gt $assetBmp.Width) { $offX = [Math]::Max(0, $assetBmp.Width - $w) }
        if ($h -lt 10 -or $w -lt 50 -or ($offX + $w) -gt $assetBmp.Width) { return -1.0 }
        $diff = 0; $total = 0
        for ($y = $y0; $y -lt [Math]::Min($shot.Height, $y0 + $h); $y += 3) {
            $ay = $y - $y0
            if ($ay -lt 0 -or $ay -ge $assetBmp.Height) { continue }
            for ($x = $x0; $x -lt [Math]::Min($shot.Width, $x0 + $w); $x += 3) {
                $ax = $offX + ($x - $x0)
                if ($ax -lt 0 -or $ax -ge $assetBmp.Width) { continue }
                $ps = $shot.GetPixel($x, $y); $pa = $assetBmp.GetPixel($ax, $ay)
                $total += 1
                if (([Math]::Abs($ps.R - $pa.R) + [Math]::Abs($ps.G - $pa.G) + [Math]::Abs($ps.B - $pa.B)) -gt 24) { $diff += 1 }
            }
        }
        if ($total -eq 0) { return -1.0 }
        return [Math]::Round(100.0 * $diff / $total, 3)
    } catch {
        return -1.0
    } finally {
        if ($shot) { $shot.Dispose() }
    }
}
function Get-MedianGap([int[]]$relXs) {
    if ($null -eq $relXs -or $relXs.Count -lt 3) { return -1.0 }
    $gaps = @()
    for ($i = 1; $i -lt $relXs.Count; $i++) { $gaps += [Math]::Abs([int]$relXs[$i] - [int]$relXs[$i - 1]) }
    $sorted = @($gaps | Sort-Object)
    $mid = [int]($sorted.Count / 2)
    if (($sorted.Count % 2) -eq 1) { return [double]$sorted[$mid] }
    return ([double]$sorted[$mid - 1] + [double]$sorted[$mid]) / 2.0
}
function Close-NewPlayerWindows($handlesBefore) {
    # Close top-level windows that appeared after $handlesBefore
    # (VLC launched by dblclick on a designated copy). WM_CLOSE
    # first; then CloseMainWindow on that pid only; last resort
    # Stop-Process on that pid only (never own app/shell/tools).
    $detail = @()
    $newWins = @()
    foreach ($w in (Get-TopLevelWindows)) {
        if ($handlesBefore -notcontains $w.Handle -and $w.Handle -ne $script:Hwnd) { $newWins += $w }
    }
    if ($newWins.Count -eq 0) { return "no-new-windows" }
    $script:PlayerHandles = @($newWins | ForEach-Object { $_.Handle })
    foreach ($w in $newWins) {
        $detail += "playerWindow handle=$($w.Handle) pid=$($w.Pid) name=[$($w.Name)] class=[$($w.ClassName)]"
        try { [void][Win32T20]::PostMessage([IntPtr]$w.Handle, 0x0010, 0, [IntPtr]::Zero); $detail += "wm-close-sent(handle=$($w.Handle))" } catch { $detail += "wm-close-err=$($_)" }
    }
    Start-Sleep -Milliseconds 2500
    $still = @()
    foreach ($w in (Get-TopLevelWindows)) {
        if ($handlesBefore -notcontains $w.Handle -and $w.Handle -ne $script:Hwnd) { $still += $w }
    }
    if ($still.Count -gt 0) {
        foreach ($w in $still) {
            $detail += "stillOpen handle=$($w.Handle) pid=$($w.Pid) name=[$($w.Name)]"
            try {
                $pr = Get-Process -Id $w.Pid -ErrorAction Stop
                $detail += "proc=$($pr.ProcessName)"
                $denied = @('powershell', 'pwsh', 'explorer', 'WindowsTerminal', 'OpenConsole', 'Code', 'devenv')
                if ($script:CurProc -and $w.Pid -eq $script:CurProc.Id) {
                    $detail += "skip-own-app-pid"
                } elseif ($denied -contains $pr.ProcessName) {
                    $detail += "skip-denied-process($($pr.ProcessName))"
                } else {
                    [void]$pr.CloseMainWindow()
                    $detail += "close-main-window-sent(pid=$($w.Pid) proc=$($pr.ProcessName))"
                }
            } catch { $detail += "proc-lookup-err=$($_)" }
        }
        Start-Sleep -Milliseconds 2500
        $still2 = @()
        foreach ($w in (Get-TopLevelWindows)) {
            if ($handlesBefore -notcontains $w.Handle -and $w.Handle -ne $script:Hwnd) { $still2 += $w }
        }
        foreach ($w in $still2) {
            try {
                $pr = Get-Process -Id $w.Pid -ErrorAction Stop
                $denied = @('powershell', 'pwsh', 'explorer', 'WindowsTerminal', 'OpenConsole', 'Code', 'devenv')
                if ($script:CurProc -and $w.Pid -eq $script:CurProc.Id) {
                    $detail += "kill-skip-own-app-pid(pid=$($w.Pid))"
                } elseif ($denied -contains $pr.ProcessName) {
                    $detail += "kill-skip-denied(pid=$($w.Pid) proc=$($pr.ProcessName))"
                } else {
                    Stop-Process -Id $w.Pid -Force -ErrorAction Stop
                    $detail += "stopped-pid=$($w.Pid) proc=$($pr.ProcessName) (launched player on designated copy)"
                }
            } catch { $detail += "kill-err=$($_)" }
        }
        Start-Sleep -Milliseconds 1200
    }
    $remaining = @()
    foreach ($w in (Get-TopLevelWindows)) {
        if ($handlesBefore -notcontains $w.Handle -and $w.Handle -ne $script:Hwnd) { $remaining += $w.Handle }
    }
    $detail += "playerWindowsRemaining=$(@($remaining) -join '|')"
    if ($remaining.Count -eq 0) { $script:PlayerHandles = @() }
    return ($detail -join '; ')
}
function Get-PlayerCmdline([int]$pidToQuery) {
    try {
        $ci = Get-CimInstance Win32_Process -Filter "ProcessId=$pidToQuery" -ErrorAction Stop
        if ($ci -and $ci.CommandLine) { return "$($ci.CommandLine)" }
        return ''
    } catch { return "cmdline-unavailable=$($_)" }
}
function Invoke-VlcSeekLeg([string]$label, [bool]$expectStartTime, [string]$shotPrefix) {
    # Dblclick right side (85% across the poster) of tile0. The
    # stepped hover first settles the Thumbnail scrub Signal at
    # x_rel_wrapper/240 (~0.84 => thumb 8 at screens=10); the
    # dblclick handler reads that Signal. Returns a hashtable.
    $item0 = $script:DiskItems[0]
    $hash0 = "$($item0.hash)"
    $file0 = "$($item0.fileName)"
    $clean0 = "$($item0.cleanName)"
    $srcCopy0 = Join-Path $SrcDir $file0
    $screens0 = [long]$item0.screens
    $duration0 = [double]$item0.duration
    $scale = [double]$script:DpiScale
    $tpBefore = Get-DiskTimesPlayed $hash0
    $handlesBefore = @((Get-TopLevelWindows) | ForEach-Object { $_.Handle })
    $detailParts = @()
    $windowSeen = @()
    $cmdline = ''
    $aimTxt = 'no-aim'
    $expectedThumb = -1; $expectedT = 0.0
    for ($attempt = 1; $attempt -le 2; $attempt++) {
        $imgs = @(Get-TileImages)
        if ($imgs.Count -lt 1) {
            $detailParts += "attempt$attempt no-tile-image"
            Start-Sleep -Milliseconds 800
            continue
        }
        $r = $imgs[0].Current.BoundingRectangle
        $targetX = [int]($r.X + 0.85 * $r.Width)
        $targetY = [int]($r.Y + $r.Height / 2)
        $wrapperLeft = $r.X - 5 * $scale
        $xRelCss = ($targetX - $wrapperLeft) / $scale
        $frac = [Math]::Max(0.0, [Math]::Min(1.0, $xRelCss / $TILE_W))
        $expectedThumb = if ($screens0 -gt 0) { [int][Math]::Min([Math]::Floor($frac * $screens0), $screens0 - 1) } else { 0 }
        $expectedT = if ($expectedThumb -le 0 -or $screens0 -eq 0) { 0.0 } else { $duration0 / ($screens0 + 1) * ($expectedThumb + 1) }
        $aimTxt = "attempt$attempt tileRect=$([int]$r.X),$([int]$r.Y) $([int]$r.Width)x$([int]$r.Height) aim=$targetX,$targetY fracCss=$([Math]::Round($frac,4)) (xRelCss=$([Math]::Round($xRelCss,1))/$TILE_W) expectedThumb=$expectedThumb expectedTsec=$([Math]::Round($expectedT,2)) duration=$duration0 screens=$screens0"
        $hov = Mouse-MoveStepped $targetX $targetY 8
        $detailParts += "$aimTxt hover=[$hov]"
        Start-Sleep -Milliseconds 900
        try { Save-FullScreenshot (Shot "$shotPrefix-pre-dblclick.png") } catch {}
        Mouse-DoubleClick $targetX $targetY
        # Poll for a new top-level window; capture title + cmdline.
        $deadlineP = (Get-Date).AddSeconds(20)
        $firstSeenAt = $null
        while ((Get-Date) -lt $deadlineP) {
            $news = @()
            foreach ($w in (Get-TopLevelWindows)) {
                if ($handlesBefore -notcontains $w.Handle -and $w.Handle -ne $script:Hwnd) { $news += $w }
            }
            if ($news.Count -ge 1) {
                if ($windowSeen.Count -eq 0) { $windowSeen = @($news); $firstSeenAt = Get-Date }
                if (-not $cmdline) {
                    foreach ($w in $windowSeen) {
                        $cl = Get-PlayerCmdline $w.Pid
                        if ($cl -and $cl -notmatch 'cmdline-unavailable') { $cmdline = $cl; break }
                    }
                }
                if ($cmdline -and ((Get-Date) - $firstSeenAt).TotalSeconds -ge 2) { break }
            }
            Start-Sleep -Milliseconds 500
        }
        # Settling poll for the disk increment (save precedes launch).
        $null = Poll-FileCond 10 { (Get-DiskTimesPlayed $hash0) -gt $tpBefore }
        try { Save-FullScreenshot (Shot "$shotPrefix-window.png") } catch {}
        if ($windowSeen.Count -ge 1) { break }
        $detailParts += "attempt$attempt no-player-window tpNow=$(Get-DiskTimesPlayed $hash0)"
        # If timesPlayed incremented but no window was captured,
        # the launch happened; do not dblclick again (would
        # double-increment). Break to close/record honestly.
        if ((Get-DiskTimesPlayed $hash0) -gt $tpBefore) { break }
    }
    $closeDetail = Close-NewPlayerWindows $handlesBefore
    try { [void][Win32T20]::SetForegroundWindow($script:Hwnd) } catch {}
    Start-Sleep -Milliseconds 600
    $tpFinal = Get-DiskTimesPlayed $hash0
    $incOk = ($tpFinal -gt $tpBefore)
    $winTxt = if ($windowSeen.Count -ge 1) { (@($windowSeen) | ForEach-Object { "handle=$($_.Handle) pid=$($_.Pid) name=[$($_.Name)] class=[$($_.ClassName)]" }) -join '; ' } else { 'none' }
    $fileMatch = $false
    $probe = "$winTxt $cmdline"
    if ($probe.Contains($file0) -or $probe.Contains($srcCopy0) -or ($clean0 -and $probe.Contains($clean0))) { $fileMatch = $true }
    $startToken = $null
    if ($cmdline -match '--start-time=([0-9]*\.?[0-9]+)') { $startToken = [double]$Matches[1] }
    $startDetail = "startTimeToken=$(if ($null -ne $startToken) { $startToken } else { 'NONE-in-cmdline' }) expectedTsec=$([Math]::Round($expectedT,2))"
    if ($expectStartTime -and $null -ne $startToken) {
        $startDetail += " tokenDeltaSec=$([Math]::Round([Math]::Abs($startToken - $expectedT),2))"
    }
    return @{
        WindowSeen = $windowSeen.Count; WindowTxt = $winTxt; Cmdline = $cmdline
        FileMatch = $fileMatch; TpBefore = $tpBefore; TpFinal = $tpFinal; IncOk = $incOk
        CloseDetail = $closeDetail; AimTxt = $aimTxt; DetailParts = ($detailParts -join '; ')
        ExpectedThumb = $expectedThumb; ExpectedT = $expectedT; StartToken = $startToken
        StartDetail = $startDetail; File0 = $file0; SrcCopy0 = $srcCopy0
    }
}

$pass = $false
$corePass = $false
$gateInputDirs = 'FAIL-DEAD'
$gateScreens = 'FAIL-DEAD'
$gateFilmActivate = 'FAIL-DEAD'
$gatePan = 'FAIL-DEAD'
$gateAspect = 'FAIL-DEAD'
$gateCtrlShift = 'FAIL-DEAD'
$gateSeekOn = 'FAIL-DEAD'
$gateToggleOff = 'FAIL-DEAD'
$gateSeekOff = 'FAIL-DEAD'
$gateThumbFinal = 'FAIL-DEAD'
$vcSettingsShaBefore = $null
$vcHubShaBefore = $null
$spikeShaBefore = @{}
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
$prevFilmTrace = $env:VHA_FILM_TRACE
$summaryExtra = @{}
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe (rebuild first)" }
    foreach ($f in @($VcHub, $VcSettings, $SpikeDir)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }
    $freeGB = [Math]::Round((Get-PSDrive C).Free / 1GB, 1)
    $note += "diskFreeGB=$freeGB vcHubPathUsed=$VcHub downloadsHubExists=$(Test-Path $DownloadsVcHub)"
    $note += "filmConstants imgH=$FILM_IMG_H fallbackW=$FILM_FALLBACK_W tileW=$TILE_W bgSize=auto140px pixelPan=-(frac*max(0,totalW-containerW))"

    # ---- VLC location (seek legs; SKIP-ENV if absent) ----
    $script:VlcPath = Find-Vlc
    $summaryExtra['vlcPath'] = "$($script:VlcPath)"
    $note += "vlcPath=$($script:VlcPath)"

    # ---- spike listing + designated copies BEFORE ----
    $spikeMp4s = Assert-SpikeListing 'before'
    foreach ($m in $spikeMp4s) { $spikeShaBefore[$m.FullName] = (Get-FileHash $m.FullName -Algorithm SHA256).Hash }
    $note += "spikeCopies=$(($spikeMp4s | ForEach-Object { "$($_.FullName) size=$($_.Length) sha=$($spikeShaBefore[$_.FullName])" }) -join '; ')"

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF...04B value BEFORE journey (asserted)" }
    if ($vcSettingsShaBefore -ne $KnownSettingsSha) { throw "guarded settings SHA differs from known 49386FF0...24F value BEFORE journey (asserted)" }

    # ---- fresh temp source layout: both designated copies FLAT ----
    if (Test-Path $SrcDir) { Remove-Item $SrcDir -Recurse -Force }
    New-Item -ItemType Directory -Path $SrcDir -Force | Out-Null
    foreach ($m in $spikeMp4s) { Copy-Item $m.FullName (Join-Path $SrcDir $m.Name) }
    $srcListing = @(Get-ChildItem $SrcDir -File | ForEach-Object { "$($_.Name)($($_.Length))" })
    $note += "tempSrc=$SrcDir files=$($srcListing -join '|')"
    if (@(Get-ChildItem $SrcDir -File).Count -ne 2) { throw "temp source does not hold exactly the 2 designated copies" }
    if (-not (Assert-SpikeShas 'after-copy' $spikeShaBefore)) { throw "spike mp4 SHA changed during temp copy (forbidden)" }
    Log-Step 'spike-layout' 'PASS' "temp source layout holds copies of both designated mp4s flat; spike originals untouched (listing 2 mp4s, SHAs unchanged)"

    # ---- fresh portable settings COPY, seeded (COPY only) ----
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $seed = Get-Content $TestSettings -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($null -eq $seed.appState) {
        $seed | Add-Member -NotePropertyName appState -NotePropertyValue (New-Object PSObject) -Force
    }
    if ($null -eq $seed.buttonSettings) {
        $seed | Add-Member -NotePropertyName buttonSettings -NotePropertyValue (New-Object PSObject) -Force
    }
    $argsBefore = ''
    try { $argsBefore = "$($seed.appState.videoPlayerArgs)" } catch {}
    if ($script:VlcPath) {
        $seed.appState.preferredVideoPlayer = $script:VlcPath
    }
    # openAtTimestamp ON in the COPY (preserve any hidden sibling).
    $oaSeed = $null
    try { $oaSeed = $seed.buttonSettings.PSObject.Properties['openAtTimestamp'].Value } catch {}
    if ($null -eq $oaSeed) {
        $oaSeed = [pscustomobject]@{ hidden = $true; toggled = $true }
        $seed.buttonSettings | Add-Member -NotePropertyName openAtTimestamp -NotePropertyValue $oaSeed -Force
    } else {
        if ($null -eq $oaSeed.PSObject.Properties['toggled']) {
            $oaSeed | Add-Member -NotePropertyName toggled -NotePropertyValue $true -Force
        } else { $oaSeed.toggled = $true }
    }
    $hsSeed = $null
    try { $hsSeed = $seed.buttonSettings.PSObject.Properties['hoverScrub'].Value } catch {}
    if ($null -eq $hsSeed) {
        $hsSeed = [pscustomobject]@{ hidden = $true; toggled = $true }
        $seed.buttonSettings | Add-Member -NotePropertyName hoverScrub -NotePropertyValue $hsSeed -Force
    } else {
        if ($null -eq $hsSeed.PSObject.Properties['toggled']) {
            $hsSeed | Add-Member -NotePropertyName toggled -NotePropertyValue $true -Force
        } else { $hsSeed.toggled = $true }
    }
    $seedJsonText = $seed | ConvertTo-Json -Depth 30
    [System.IO.File]::WriteAllText($TestSettings, $seedJsonText, (New-Object System.Text.UTF8Encoding $false))
    $copyPrefAfterSeed = Get-CopyPreferred
    $copyOaAfterSeed = Get-SettingToggle $TestSettings 'openAtTimestamp'
    $copyHsAfterSeed = Get-SettingToggle $TestSettings 'hoverScrub'
    $note += "settingsCopySeeded preferred=[$copyPrefAfterSeed] (vlcPath=$($script:VlcPath)) openAtTimestamp=$copyOaAfterSeed hoverScrub=$copyHsAfterSeed videoPlayerArgsBeforeSeed=[$argsBefore] copySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash) (COPY ONLY; guarded original untouched)"
    $summaryExtra['copyPreferredAfterSeed'] = "$copyPrefAfterSeed"
    $summaryExtra['copyOpenAtTimestampAfterSeed'] = "$copyOaAfterSeed"
    $summaryExtra['videoPlayerArgsInCopy'] = "$argsBefore"
    if ((Get-FileHash $VcSettings -Algorithm SHA256).Hash -ne $vcSettingsShaBefore) { throw "guarded settings SHA changed during COPY seeding (forbidden)" }
    if ($script:VlcPath) {
        if ($copyPrefAfterSeed -ne $script:VlcPath) { throw "settings COPY preferredVideoPlayer seeding did not stick: [$copyPrefAfterSeed]" }
        if ($copyOaAfterSeed -ne $true) { throw "settings COPY openAtTimestamp seeding did not stick: $copyOaAfterSeed" }
    }
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutFresh=$HubOut hubPath=$HubPath assetDir=$AssetDir"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable
    # App-side width-measurement trace (fix wave): the app
    # appends every get_client_rect/scroll_size attempt result
    # here when VHA_FILM_TRACE is set (inherited by Launch-App).
    # Fresh file per run so the Ctrl+Shift gate reads only this
    # run's resolutions.
    if (Test-Path $FilmTrace) { Remove-Item $FilmTrace -Force }
    $env:VHA_FILM_TRACE = $FilmTrace
    $note += "filmTracePath=$FilmTrace (VHA_FILM_TRACE set for app launch)"

    # ================= Launch: wizard import =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task20-00-launch.png')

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
    [void][Win32T20]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task20-01-wizard-filled.png') } catch {}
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
            if (@($j.images).Count -ne 2) { return $false }
            foreach ($im in @($j.images)) { if ($null -eq $im.PSObject.Properties['screens']) { return $false } }
            return $true
        } catch { return $false }
    }
    $note += "diskHubImages2ScreensPoll=$hubOkPoll"
    if (-not $hubOkPoll) { throw "copy hub on disk does not hold 2 images with screens after wizard import" }
    $filmOk = Poll-FileCond 120 {
        $t = @()
        $fd = Join-Path $AssetDir 'filmstrips'
        if (Test-Path $fd) { $t = @(Get-ChildItem $fd -Filter *.jpg) }
        return ($t.Count -ge 2)
    }
    $filmCount = 0
    $filmDir = Join-Path $AssetDir 'filmstrips'
    if (Test-Path $filmDir) { $filmCount = @(Get-ChildItem $filmDir -Filter *.jpg).Count }
    $note += "filmstripsReady=$filmOk count=$filmCount dir=$filmDir"
    Save-FullScreenshot (Shot 'task20-02-grid-after-wizard.png')
    $hubNow = (Read-JsonRetry $HubPath 20).Json
    if ($null -eq $hubNow) { throw "copy hub .vha2 not readable after wizard import" }
    $script:DiskItems = @($hubNow.images)
    $imgDesc = @($script:DiskItems | ForEach-Object {
        $ds = $null; $p = $_.PSObject.Properties['defaultScreen']; if ($null -ne $p) { $ds = $p.Value }
        "file=$($_.fileName) hash=$($_.hash) screens=$($_.screens) dur=$($_.duration) clean=[$($_.cleanName)] tp=$($_.timesPlayed) defaultScreen=$ds"
    })
    $note += "diskImages=[$($imgDesc -join '; ')] screenshotSettings=$(try { $hubNow.screenshotSettings | ConvertTo-Json -Compress } catch { '?' })"
    # inputDirs asserted EXACTLY the scenario source dir (pre-legs gate).
    $dirProps = @($hubNow.inputDirs.PSObject.Properties)
    $p0 = if ($dirProps.Count -ge 1) { "$($dirProps[0].Value.path)" } else { '' }
    $inputDirsOk = ($dirProps.Count -eq 1) -and ($p0.TrimEnd('\') -eq $SrcDir.TrimEnd('\'))
    $gateInputDirs = if ($inputDirsOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'hub-inputdirs-exact' $gateInputDirs "copy hub inputDirs count=$($dirProps.Count) path0=[$p0] expectedExact=[$SrcDir] (wizard-created hub; asserted before any leg)"
    Log-Step 'wizard-import' 'PASS' "2 videos imported from temp source copies (flat); filmstripsReady=$filmOk count=$filmCount"

    $script:ExpectedTitles = @()
    for ($i = 0; $i -lt $script:DiskItems.Count; $i++) {
        $script:ExpectedTitles += @{ DiskIndex = $i; Title = (Get-HubTitle $script:DiskItems[$i]) }
    }
    $expectDesc = @()
    $screensOk = ($script:DiskItems.Count -eq 2)
    for ($i = 0; $i -lt $script:DiskItems.Count; $i++) {
        $scr = [long]$script:DiskItems[$i].screens
        if ($scr -le 0) { $screensOk = $false }
        $expectDesc += "item$i hash=$($script:DiskItems[$i].hash) screens=$scr title=[$($script:ExpectedTitles[$i].Title)] file=[$($script:DiskItems[$i].fileName)]"
    }
    $gateScreens = if ($screensOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'wizard-screens-derived' $gateScreens "2 disk items with screens>0 read from copy .vha2: [$($expectDesc -join '; ')] (screenshot task20-02-grid-after-wizard.png)"
    $summaryExtra['screens'] = (@($script:DiskItems | ForEach-Object { "$($_.screens)" }) -join '|')
    if (-not $filmOk) { throw "filmstrip assets not ready (count=$filmCount); pan leg needs the strip image" }

    # ================= Activate Filmstrip (toolbar) =================
    $scale0 = [double]$script:DpiScale
    $wrTop = Get-WindowRectSafe
    Mouse-WheelAt ([int]($wrTop.Left + 400)) ([int]($wrTop.Bottom - 90)) (-8)
    Start-Sleep -Milliseconds 600
    $root = Get-Root
    $filmInvoked = Invoke-ButtonByName $root $BtnFilm
    $filmGeomWait = $null
    for ($wi = 0; $wi -lt 30; $wi++) {
        Start-Sleep -Milliseconds 500
        $gW = Get-FilmGeom
        if (@($gW.Items).Count -ge 1) { $filmGeomWait = $gW; break }
    }
    $ensFilm0 = Ensure-FilmItemVisible 0
    $note += "filmActivate invoked=$filmInvoked ensureItem0=[$ensFilm0]"
    try { Save-FullScreenshot (Shot 'task20-03-filmstrip-initial.png') } catch {}
    try { $null = Dump-UIA 'filmstrip-initial' } catch {}
    $geomF = Get-FilmGeom
    $filmItemsTxt = (@($geomF.Items) | ForEach-Object { "item$($_.DiskIndex) title=[$($_.TitleName)] rect=$(($_.TitleRect | ConvertTo-Json -Compress))" }) -join '; '
    $gateFilmActivate = if ($filmInvoked -and (@($geomF.Items).Count -ge 1)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'filmstrip-activate' $gateFilmActivate "toolbar Filmstrip button [$BtnFilm] invoked=$filmInvoked; filmstrip titles found=$(@($geomF.Items).Count) [$filmItemsTxt] client=$(($geomF.Client | ConvertTo-Json -Compress)) detailsHeadX=$($geomF.DetailsHeadX) scale=$scale0 (screenshot task20-03-filmstrip-initial.png, dump-filmstrip-initial.txt)"

    # ================= Pan leg: hover LEFT vs RIGHT =================
    $targetItem = $script:DiskItems[0]
    $targetHash = "$($targetItem.hash)"
    $targetScreens = [long]$targetItem.screens
    $ensPan = Ensure-FilmItemVisible 0
    $geomP = Get-FilmGeom
    $giP = Find-FilmItem $geomP 0
    if ($null -eq $giP) {
        $gatePan = 'FAIL'
        $gateAspect = 'FAIL'
        Log-Gate 'filmstrip-hover-pan' $gatePan "item0 title/geometry not found in Filmstrip; pan leg could not be aimed (ensure=[$ensPan])"
        Log-Gate 'filmstrip-frame-aspect' $gateAspect "not applicable: item0 geometry missing (ensure=[$ensPan])"
        $summaryExtra['panDiffPct'] = '-1'
        $summaryExtra['panDiffLM'] = '-1'
        $summaryExtra['panDiffMR'] = '-1'
        $summaryExtra['seamLeft'] = 'n/a'
        $summaryExtra['seamMid'] = 'n/a'
        $summaryExtra['seamRight'] = 'n/a'
        $summaryExtra['endpointAsset'] = 'n/a (geometry missing)'
    } else {
        $sgP = Get-FilmStripGeom $giP $geomP
        $summaryExtra['rowWidthCssEst'] = "$($sgP.RowWcssEst)"
        $summaryExtra['stripGeom'] = "wrapperLeft=$($sgP.WrapperLeft) wrapperRightEst=$($sgP.WrapperRightEst) stripLeft=$($sgP.StripLeft) stripRight=$($sgP.StripRight) scanSrc=$($sgP.ScanSrc) stripTop=$($sgP.StripTop) stripH=$($sgP.StripH) paneLeftEst=$($sgP.PaneLeftEst) scale=$($sgP.Scale)"
        $note += "panGeom ensure=[$ensPan] $($summaryExtra['stripGeom']) titleRect=$(($giP.TitleRect | ConvertTo-Json -Compress))"
        $stripCy = [int]($sgP.StripTop + $sgP.StripH / 2)
        $leftX = [int]($sgP.WrapperLeft + 0.06 * $sgP.RowWcssEst * $scale0)
        $midX = [int]($sgP.WrapperLeft + 0.50 * $sgP.RowWcssEst * $scale0)
        $rightX = [int]($sgP.WrapperLeft + 0.94 * $sgP.RowWcssEst * $scale0)
        $hovL = Mouse-MoveStepped $leftX $stripCy 10
        Start-Sleep -Milliseconds 1300
        $shotL = Shot 'task20-04-film-hover-left.png'
        Save-FullScreenshot $shotL
        $cropLInfo = Save-StripCrop (Shot 'task20-04b-film-crop-left.png') $sgP.Region
        $hovM = Mouse-MoveStepped $midX $stripCy 10
        Start-Sleep -Milliseconds 1300
        $shotM = Shot 'task20-04m-film-hover-mid.png'
        Save-FullScreenshot $shotM
        $cropMInfo = Save-StripCrop (Shot 'task20-04mb-film-crop-mid.png') $sgP.Region
        $hovR = Mouse-MoveStepped $rightX $stripCy 10
        Start-Sleep -Milliseconds 1300
        $shotR = Shot 'task20-05-film-hover-right.png'
        Save-FullScreenshot $shotR
        $cropRInfo = Save-StripCrop (Shot 'task20-05b-film-crop-right.png') $sgP.Region
        $diffPct = Region-DiffPct $shotL $shotR $sgP.Region
        $diffLM = Region-DiffPct $shotL $shotM $sgP.Region
        $diffMR = Region-DiffPct $shotM $shotR $sgP.Region
        $seamL = Get-SeamStats $shotL $sgP.Region
        $seamM = Get-SeamStats $shotM $sgP.Region
        $seamR = Get-SeamStats $shotR $sgP.Region
        $summaryExtra['panDiffPct'] = "$diffPct"
        $summaryExtra['panDiffLM'] = "$diffLM"
        $summaryExtra['panDiffMR'] = "$diffMR"
        $summaryExtra['seamLeft'] = "$($seamL.Detail)"
        $summaryExtra['seamMid'] = "$($seamM.Detail)"
        $summaryExtra['seamRight'] = "$($seamR.Detail)"
        # Endpoint content checks (fix-wave ruling; AND semantics).
        # (a) Seam geometry: aspect-correct frames seam every
        # frameW*scale phys px; LEFT (frac .06) first seam sits
        # ~1 spacing minus the small pan offset from the left
        # edge; RIGHT (frac .94) last seam sits ~1 spacing from
        # the right edge. Median inter-seam gaps must match the
        # frame spacing within [0.6, 1.4]x on both ends.
        $frameSpacingPhys = (140.0 * 16.0 / 9.0) * $scale0
        $regionW = [double]$sgP.Region.W
        $firstL = if (@($seamL.RelXs).Count -ge 1) { [double]$seamL.RelXs[0] } else { -1.0 }
        $lastR = if (@($seamR.RelXs).Count -ge 1) { [double]$seamR.RelXs[@($seamR.RelXs).Count - 1] } else { -1.0 }
        $gapL = Get-MedianGap @($seamL.RelXs)
        $gapR = Get-MedianGap @($seamR.RelXs)
        $seamEndsOk = ($firstL -ge 0.35 * $frameSpacingPhys) -and ($firstL -le 1.65 * $frameSpacingPhys) -and ($lastR -ge ($regionW - 1.65 * $frameSpacingPhys)) -and ($lastR -le ($regionW - 0.35 * $frameSpacingPhys))
        $gapOk = ($gapL -ge 0.6 * $frameSpacingPhys) -and ($gapL -le 1.4 * $frameSpacingPhys) -and ($gapR -ge 0.6 * $frameSpacingPhys) -and ($gapR -le 1.4 * $frameSpacingPhys)
        # (b) Asset-window content: each endpoint crop must match
        # the asset window at its own pan offset far better
        # (5pt margin) than the opposite-end window. Offset math
        # mirrors the app pixel pan in physical px.
        $totalCss = [double]$targetScreens * (140.0 * 16.0 / 9.0)
        $containerCss = [Math]::Max(0.0, [double]$sgP.RowWcssEst - 10.0)
        $travelCss = [Math]::Max(0.0, $totalCss - $containerCss)
        $offL = [int][Math]::Round(0.06 * $travelCss * $scale0)
        $offM = [int][Math]::Round(0.50 * $travelCss * $scale0)
        $offR = [int][Math]::Round(0.94 * $travelCss * $scale0)
        $offMax = [int][Math]::Round($travelCss * $scale0)
        $assetPath = Join-Path $AssetDir "filmstrips\$targetHash.jpg"
        $assetBmp = $null
        $diffLc = -1.0; $diffLw = -1.0; $diffMc = -1.0; $diffRc = -1.0; $diffRw = -1.0
        try {
            if (Test-Path $assetPath) {
                $assetBmp = Get-AssetScaledBmp $assetPath $sgP.Region.H ([int][Math]::Round($totalCss * $scale0))
            }
            if ($null -ne $assetBmp) {
                $diffLc = Get-AssetWindowDiffPct $shotL $sgP.Region $assetBmp $offL
                $diffLw = Get-AssetWindowDiffPct $shotL $sgP.Region $assetBmp $offMax
                $diffMc = Get-AssetWindowDiffPct $shotM $sgP.Region $assetBmp $offM
                $diffRc = Get-AssetWindowDiffPct $shotR $sgP.Region $assetBmp $offR
                $diffRw = Get-AssetWindowDiffPct $shotR $sgP.Region $assetBmp 0
            }
        } catch {
            $note += "assetWindowErr=$($_)"
        } finally {
            if ($null -ne $assetBmp) { $assetBmp.Dispose() }
        }
        $assetEndsOk = ($diffLc -ge 0) -and ($diffRc -ge 0) -and (($diffLc + 5.0) -lt $diffLw) -and (($diffRc + 5.0) -lt $diffRw)
        $summaryExtra['endpointAsset'] = "assetExists=$(Test-Path $assetPath) totalCss=$([Math]::Round($totalCss,1)) containerCss=$([Math]::Round($containerCss,1)) travelCss=$([Math]::Round($travelCss,1)) offL=$offL offM=$offM offR=$offR offMax=$offMax diffLc=$diffLc diffLw=$diffLw diffMc=$diffMc diffRc=$diffRc diffRw=$diffRw assetEndsOk=$assetEndsOk seamEndsOk=$seamEndsOk gapOk=$gapOk (gapL=$([Math]::Round($gapL,1)) gapR=$([Math]::Round($gapR,1)) spacingPhys=$([Math]::Round($frameSpacingPhys,1)) firstL=$firstL lastR=$lastR regionW=$regionW)"
        $note += "endpointChecks $($summaryExtra['endpointAsset'])"
        $panOk = ($diffPct -ge 3.0) -and ($diffLM -ge 3.0) -and ($diffMR -ge 3.0) -and $assetEndsOk
        $gatePan = if ($panOk) { 'PASS' } else { 'FAIL' }
        Log-Gate 'filmstrip-hover-pan' $gatePan "hover LEFT (x=$leftX frac~0.06 $hovL) / MID (x=$midX frac~0.50 $hovM) / RIGHT (x=$rightX frac~0.94 $hovR) on item0 row (hash=$targetHash screens=$targetScreens stripTop=$($sgP.StripTop) stripHphys=$($sgP.StripH) rowWcssEst=$($sgP.RowWcssEst)): strip-region pixel diffs L-R=$diffPct% L-M=$diffLM% M-R=$diffMR% (each threshold 3%, AND); endpoint asset windows: LEFT correctOffDiff=$diffLc% vs wrongEndDiff=$diffLw%; RIGHT correctOffDiff=$diffRc% vs wrongEndDiff=$diffRw% (correct must win by >5pts, MID correctOffDiff=$diffMc%); assetEndsOk=$assetEndsOk; $cropLInfo; $cropMInfo; $cropRInfo (screenshots task20-04/04m/05 + crops 04b/04mb/05b; dumps dump-filmstrip-initial.txt)"
        # Aspect verdict (AND semantics, fix wave): BOTH endpoint
        # hovers AND the midpoint need >=3 INTERNAL sustained
        # seams at ~frame spacing, with endpoint seam positions
        # consistent with the first/last frame regions.
        $aspectPass = ([int]$seamL.Count -ge 3) -and ([int]$seamR.Count -ge 3) -and ([int]$seamM.Count -ge 3) -and $seamEndsOk -and $gapOk
        $gateAspect = if ($aspectPass) { 'PASS' } else { 'FAIL' }
        Log-Gate 'filmstrip-frame-aspect' $gateAspect "frame-aspect adjudication (AND): LEFT $($seamL.Detail); MID $($seamM.Detail); RIGHT $($seamR.Detail); seamEndsOk=$seamEndsOk (firstL=$firstL in [0.35,1.65]xspacing=$([Math]::Round($frameSpacingPhys,1)); lastR=$lastR in [regionW-1.65sp, regionW-0.35sp], regionW=$regionW); gapOk=$gapOk (median gaps L=$([Math]::Round($gapL,1)) R=$([Math]::Round($gapR,1)) vs spacing $spacingPhys). Aspect-correct (auto 140px, ~249 CSS frames) expects >=3 INTERNAL seams at BOTH ends AND midpoint plus endpoint positions above; pre-fix screens*100% sizing stretched each frame to container width (recorded LEFT=1/RIGHT=0). PASS=aspect-correct frames at both ends; FAIL otherwise (screenshots task20-04/04m/05, crops for eyeball)"
    }

    # ================= Ctrl+Shift+click defaultScreen =================
    # TWO distinguishing click points (fix-wave ruling 4), each
    # at a frac where measured-width and 1000px-fallback predict
    # different indices: 0.59 -> measured 5 vs fallback 6;
    # 0.85 -> measured 8 vs fallback 9 (screens=10, row ~1089
    # CSS). Gate (AND): disk equals the MEASURED expectation at
    # BOTH points AND the app VHA_FILM_TRACE log shows a
    # measured width within 20 CSS px of the script estimate.
    # The gesture toggles on re-click of the SAME thumb, so
    # each point is clicked exactly once; a second click at a
    # different bin sets that bin (recorded, not retried).
    $ensCs = Ensure-FilmItemVisible 0
    $geomC = Get-FilmGeom
    $giC = Find-FilmItem $geomC 0
    if ($null -eq $giC) {
        $gateCtrlShift = 'FAIL'
        Log-Gate 'filmstrip-ctrlshift-defaultscreen' $gateCtrlShift "item0 geometry not found in Filmstrip; Ctrl+Shift leg could not be aimed (ensure=[$ensCs])"
        $summaryExtra['expectedMeasured'] = '?'
        $summaryExtra['expectedFallback'] = '?'
        $summaryExtra['actualDefaultScreen'] = 'none'
    } else {
        $csPoints = @(
            @{ Label = 'p1'; Frac = 0.59 },
            @{ Label = 'p2'; Frac = 0.85 }
        )
        $csResults = @()
        $csRowW = 0.0
        $csFinalVal = $null
        foreach ($pt in $csPoints) {
            $geomC2 = Get-FilmGeom
            $giC2 = Find-FilmItem $geomC2 0
            if ($null -eq $giC2) {
                $csResults += "$($pt.Label) NO-GEOM"
                continue
            }
            $sgC = Get-FilmStripGeom $giC2 $geomC2
            $csRowW = [double]$sgC.RowWcssEst
            $fracClick = [double]$pt.Frac
            $expM = if ($targetScreens -gt 0) { [int][Math]::Min([Math]::Floor($fracClick * $targetScreens), $targetScreens - 1) } else { 0 }
            $fracFb = [Math]::Max(0.0, [Math]::Min(1.0, $fracClick * $csRowW / $FILM_FALLBACK_W))
            $expF = if ($targetScreens -gt 0) { [int][Math]::Min([Math]::Floor($fracFb * $targetScreens), $targetScreens - 1) } else { 0 }
            $beforeDs = Get-DiskDefaultScreen $targetHash
            $beforeRaw = "$($beforeDs.Raw)"
            $clickX = [int]($sgC.WrapperLeft + $fracClick * $csRowW * $scale0)
            $clickY = [int]($sgC.StripTop + $sgC.StripH / 2)
            $how = Chord-Mouse-Click $clickX $clickY
            # Poll until disk shows the measured expectation or
            # any changed value (a wrong value is a recorded
            # app result; never re-click the same point).
            $diskNow = Get-DiskDefaultScreen $targetHash
            $deadlineCs = (Get-Date).AddSeconds(14)
            while ((Get-Date) -lt $deadlineCs) {
                $diskNow = Get-DiskDefaultScreen $targetHash
                if ($diskNow.Present -and (($diskNow.Value -eq $expM) -or ("$($diskNow.Raw)" -ne $beforeRaw))) { break }
                Start-Sleep -Milliseconds 500
            }
            $csFinalVal = $diskNow.Value
            $ptOk = $diskNow.Present -and ($diskNow.Value -eq $expM)
            $csResults += "$($pt.Label) frac=$fracClick aim=$clickX,$clickY ($how) rowWcssEst=$csRowW expMeasured=$expM expFallback=$expF (fracFallback=$([Math]::Round($fracFb,4))) diskBefore=$beforeRaw diskAfter present=$($diskNow.Present) value=$($diskNow.Raw) pointOk=$ptOk"
            $note += "ctrlShift$($pt.Label) frac=$fracClick rowWcssEst=$csRowW expMeasured=$expM expFallback=$expF diskBefore=$beforeRaw diskAfter=$($diskNow.Raw) pointOk=$ptOk wrapperLeft=$($sgC.WrapperLeft) stripTop=$($sgC.StripTop) ensure=[$ensCs]"
            if ($pt.Label -eq 'p1') {
                $summaryExtra['expectedMeasured'] = "$expM"
                $summaryExtra['expectedFallback'] = "$expF"
                $summaryExtra['csPoint1Disk'] = "$($diskNow.Raw)"
            } else {
                $summaryExtra['expectedMeasured2'] = "$expM"
                $summaryExtra['expectedFallback2'] = "$expF"
                $summaryExtra['csPoint2Disk'] = "$($diskNow.Raw)"
            }
            $summaryExtra['rowWidthCssEstCs'] = "$csRowW"
            try { Save-FullScreenshot (Shot "task20-06$($pt.Label)-ctrlshift-after.png") } catch {}
        }
        # App-side measurement proof: parse VHA_FILM_TRACE.
        $traceWidths = @()
        $traceSample = @()
        try {
            if (Test-Path $FilmTrace) {
                $traceLines = @(Get-Content $FilmTrace -Encoding UTF8 -ErrorAction Stop)
                foreach ($tl in $traceLines) {
                    if ($tl -match 'width=([0-9]+(?:\.[0-9]+)?)') { $traceWidths += [double]$Matches[1] }
                    if ($traceSample.Count -lt 6) { $traceSample += $tl }
                }
                $summaryExtra['filmTraceLines'] = "$($traceLines.Count)"
                $summaryExtra['filmTraceSample'] = ($traceSample -join ' | ')
            } else {
                $summaryExtra['filmTraceLines'] = 'MISSING'
            }
        } catch {
            $summaryExtra['filmTraceLines'] = "parse-err=$($_)"
        }
        $traceOk = $false
        $traceBestDelta = -1.0
        if ($traceWidths.Count -ge 1 -and $csRowW -gt 0) {
            $best = $null; $bestDelta = [double]::MaxValue
            foreach ($tw in $traceWidths) {
                $d = [Math]::Abs($tw - $csRowW)
                if ($d -lt $bestDelta) { $bestDelta = $d; $best = $tw }
            }
            $traceBestDelta = [Math]::Round($bestDelta, 2)
            $traceOk = ($bestDelta -le 20.0)
            $summaryExtra['filmTraceBestWidth'] = "$best"
        }
        $summaryExtra['filmTraceOk'] = "$traceOk"
        $summaryExtra['filmTraceBestDeltaCss'] = "$traceBestDelta"
        $summaryExtra['actualDefaultScreen'] = "$csFinalVal"
        $pointsOk = ($csResults -join '; ') -match 'p1 .*pointOk=True' -and ($csResults -join '; ') -match 'p2 .*pointOk=True'
        $gateCtrlShift = if ($pointsOk -and $traceOk) { 'PASS' } else { 'FAIL' }
        Log-Gate 'filmstrip-ctrlshift-defaultscreen' $gateCtrlShift "Ctrl+Shift+click (keybd held, once per point) on item0 filmstrip row at TWO fracs of script-measured row width rowWcssEstCs=$csRowW CSS (scale=$scale0): [$($csResults -join '; ')]; appTrace: lines=$($summaryExtra['filmTraceLines']) widthsParsed=$(@($traceWidths).Count) bestWidth=$($summaryExtra['filmTraceBestWidth']) bestDeltaCss=$traceBestDelta traceOk(within20)=$traceOk sample=[$($summaryExtra['filmTraceSample'])] (screenshots task20-06p1/p2-ctrlshift-after.png; full trace in task20-out/film-trace.log)"
    }

    # ================= Back to Thumbnail =================
    $root = Get-Root
    $thumbInvoked = Invoke-ButtonByName $root $BtnThumb
    Start-Sleep -Milliseconds 1000
    $wrT = Get-WindowRectSafe
    Mouse-WheelAt ([int]($wrT.Left + 400)) ([int]($wrT.Bottom - 90)) (-8)
    $gridThumb = $null
    for ($i = 0; $i -lt 40 -and $null -eq $gridThumb; $i++) {
        try { $gridThumb = Test-TextPresent (Get-Root) $NeedleGrid2 } catch {}
        if ($null -eq $gridThumb) { Start-Sleep -Milliseconds 500 }
    }
    $tileImgsPre = @(Get-TileImages)
    $totalPre = Get-GridTotalNow
    $note += "thumbPreSeek invoked=$thumbInvoked grid=[$gridThumb] total=$totalPre tileImages=$($tileImgsPre.Count)"
    try { Save-FullScreenshot (Shot 'task20-07-thumbnail-preseek.png') } catch {}

    # ================= Seek ON leg (VLC) =================
    if (-not $script:VlcPath) {
        $gateSeekOn = 'SKIP-ENV'
        $summaryExtra['seekOnWindow'] = 'SKIP-ENV'
        $summaryExtra['seekOnCmdline'] = 'SKIP-ENV (no vlc.exe located)'
        $summaryExtra['seekOnTp'] = 'n/a'
        Log-Gate 'seek-on-vlc-launch' $gateSeekOn "no vlc.exe located via PATH/registry/common paths; leg skipped (brief SKIP-ENV path)"
    } else {
        $copyOaPreOn = Get-SettingToggle $TestSettings 'openAtTimestamp'
        $copyPrefPreOn = Get-CopyPreferred
        $note += "seekOnPre copyOpenAtTimestamp=$copyOaPreOn copyPreferred=[$copyPrefPreOn] vlcPath=$($script:VlcPath)"
        $legOn = Invoke-VlcSeekLeg 'on' $true 'task20-08-seek-on'
        $summaryExtra['seekOnWindow'] = "$($legOn.WindowTxt)"
        $summaryExtra['seekOnCmdline'] = "$($legOn.Cmdline)"
        $summaryExtra['seekOnTp'] = "$($legOn.TpBefore)->$($legOn.TpFinal)"
        $summaryExtra['seekOnAim'] = "$($legOn.AimTxt)"
        $tokenOkDetail = ''
        if ($legOn.Cmdline) {
            if ($null -ne $legOn.StartToken) {
                $tokenOkDetail = " argv --start-time=$($legOn.StartToken) vs expected~$([Math]::Round($legOn.ExpectedT,2)) delta=$([Math]::Round([Math]::Abs([double]$legOn.StartToken - [double]$legOn.ExpectedT),2))s"
            } else {
                $tokenOkDetail = " argv has NO --start-time token despite openAtTimestamp ON in COPY (expected ~$([Math]::Round($legOn.ExpectedT,2))s)"
            }
        } else {
            $tokenOkDetail = " argv unavailable (process cmdline not readable; expected ~$([Math]::Round($legOn.ExpectedT,2))s)"
        }
        # Fix-wave tightening: ON requires the token PRESENT
        # within 0.01s of expected (a missing/unreadable token
        # is a FAIL, recorded — not a soft pass).
        $onTokenOk = ($null -ne $legOn.StartToken) -and ([Math]::Abs([double]$legOn.StartToken - [double]$legOn.ExpectedT) -le 0.01)
        $onPass = ($legOn.WindowSeen -ge 1) -and $legOn.FileMatch -and $legOn.IncOk -and $onTokenOk
        $gateSeekOn = if ($onPass) { 'PASS' } else { 'FAIL' }
        Log-Gate 'seek-on-vlc-launch' $gateSeekOn "openAtTimestamp ON in settings COPY (disk=$copyOaPreOn preferred=[$copyPrefPreOn]); dblclick right side of tile0 (designated COPY $($legOn.SrcCopy0)): $($legOn.AimTxt); newPlayerWindow=$($legOn.WindowSeen) [$($legOn.WindowTxt)] fileMatchTitleOrCmdline=$($legOn.FileMatch); cmdline=[$($legOn.Cmdline)];$tokenOkDetail; disk timesPlayed $($legOn.TpBefore)->$($legOn.TpFinal) incremented=$($legOn.IncOk); playerClose: $($legOn.CloseDetail); legParts: $($legOn.DetailParts) (screenshots task20-08-seek-on-pre-dblclick/window.png)"
    }

    # ================= Toggle OFF (Settings GUI) =================
    if (-not $script:VlcPath) {
        $gateToggleOff = 'SKIP-ENV'
        $gateSeekOff = 'SKIP-ENV'
        $summaryExtra['toggleOffHow'] = 'SKIP-ENV (no vlc.exe; toggle leg not run)'
        $summaryExtra['seekOffWindow'] = 'SKIP-ENV'
        $summaryExtra['seekOffCmdline'] = 'SKIP-ENV (no vlc.exe located)'
        $summaryExtra['seekOffTp'] = 'n/a'
        Log-Gate 'seek-toggle-off-copy' $gateToggleOff "SKIP-ENV (no vlc.exe); Settings toggle-off leg not run"
        Log-Gate 'seek-off-vlc-launch' $gateSeekOff "SKIP-ENV (no vlc.exe located)"
    } else {
        $root = Get-Root
        if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings button not invoked (toggle-off leg)" }
        Start-Sleep -Milliseconds 1500
        $cbPre = Find-CheckBoxByAria (Get-Root) 'openAtTimestamp'
        $stPre = if ($null -ne $cbPre) { Get-CheckBoxToggleState $cbPre } else { 'notfound' }
        $note += "toggleOffPre checkboxState=$stPre copyDisk=$(Get-SettingToggle $TestSettings 'openAtTimestamp')"
        try { Save-FullScreenshot (Shot 'task20-09-settings-before-toggle-off.png') } catch {}
        $toggleHow = Toggle-CheckboxToState 'openAtTimestamp' $false
        $note += "toggleOffHow=$toggleHow"
        $summaryExtra['toggleOffHow'] = "$toggleHow preState=$stPre"
        $copyOffPoll = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'openAtTimestamp') -eq $false }
        $copyAfterOff = Get-SettingToggle $TestSettings 'openAtTimestamp'
        try { Save-FullScreenshot (Shot 'task20-10-settings-after-toggle-off.png') } catch {}
        $offOk = $copyOffPoll -and ($copyAfterOff -eq $false) -and ($toggleHow -notmatch 'FAILED')
        $gateToggleOff = if ($offOk) { 'PASS' } else { 'FAIL' }
        Log-Gate 'seek-toggle-off-copy' $gateToggleOff "Settings GUI checkbox [openAtTimestamp] toggled OFF: $toggleHow; settings COPY disk toggled=$copyAfterOff pollOk=$copyOffPoll (expected False; screenshots task20-09/10)"
        # Back Home (Persons -> Back to Home), ensure Thumbnail tiles.
        $homeHow = Return-Home-FromSettings 2
        $note += "returnHomeAfterToggle=[$homeHow] copyDiskNow=$(Get-SettingToggle $TestSettings 'openAtTimestamp')"
        Start-Sleep -Milliseconds 800
        $imgsBack = @(Get-TileImages)
        if ($imgsBack.Count -lt 2) {
            $root = Get-Root
            $null = Invoke-ButtonByName $root $BtnThumb
            Start-Sleep -Milliseconds 1200
            $imgsBack = @(Get-TileImages)
            $note += "thumbReinvokeForOffLeg tileImages=$($imgsBack.Count)"
        }
        try { Save-FullScreenshot (Shot 'task20-11-thumbnail-pre-seek-off.png') } catch {}

        # ================= Seek OFF leg (VLC, template path) =================
        $copyOaPreOff = Get-SettingToggle $TestSettings 'openAtTimestamp'
        $legOff = Invoke-VlcSeekLeg 'off' $false 'task20-12-seek-off'
        $summaryExtra['seekOffWindow'] = "$($legOff.WindowTxt)"
        $summaryExtra['seekOffCmdline'] = "$($legOff.Cmdline)"
        $summaryExtra['seekOffTp'] = "$($legOff.TpBefore)->$($legOff.TpFinal)"
        $summaryExtra['seekOffAim'] = "$($legOff.AimTxt)"
        $offTokenDetail = ''
        if ($legOff.Cmdline) {
            if ($null -ne $legOff.StartToken) {
                $offTokenDetail = " argv HAS --start-time=$($legOff.StartToken) despite toggle OFF (template-only path expected; COPY videoPlayerArgs=[$($summaryExtra['videoPlayerArgsInCopy'])])"
            } else {
                $offTokenDetail = " argv has no --start-time (template-only path, as expected with toggle OFF)"
            }
        } else {
            $offTokenDetail = " argv unavailable (process cmdline not readable)"
        }
        # Fix-wave tightening: OFF requires the token ABSENT
        # from a readable cmdline (unreadable cmdline = FAIL).
        $offTokenOk = [bool]$legOff.Cmdline -and ($null -eq $legOff.StartToken)
        $offPass = ($legOff.WindowSeen -ge 1) -and $legOff.FileMatch -and $legOff.IncOk -and $offTokenOk
        $gateSeekOff = if ($offPass) { 'PASS' } else { 'FAIL' }
        Log-Gate 'seek-off-vlc-launch' $gateSeekOff "openAtTimestamp OFF in settings COPY (disk=$copyOaPreOff after GUI toggle); dblclick right side of tile0 (designated COPY $($legOff.SrcCopy0)): $($legOff.AimTxt); newPlayerWindow=$($legOff.WindowSeen) [$($legOff.WindowTxt)] fileMatchTitleOrCmdline=$($legOff.FileMatch); cmdline=[$($legOff.Cmdline)];$offTokenDetail; disk timesPlayed $($legOff.TpBefore)->$($legOff.TpFinal) incremented=$($legOff.IncOk); playerClose: $($legOff.CloseDetail); legParts: $($legOff.DetailParts) (screenshots task20-12-seek-off-pre-dblclick/window.png)"
    }

    # ================= Thumbnail regression (final) =================
    $totalFinal = Get-GridTotalNow
    $gridFinal = Test-TextPresent (Get-Root) $NeedleGrid2
    $tileImgsFinal = @(Get-TileImages)
    try { Save-FullScreenshot (Shot 'task20-13-thumbnail-final.png') } catch {}
    $gateThumbFinal = if (($null -ne $gridFinal) -and ($totalFinal -eq 2) -and ($tileImgsFinal.Count -ge 2)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'thumbnail-regression-final' $gateThumbFinal "after seek legs: grid=[$gridFinal] total=$totalFinal tileImages=$($tileImgsFinal.Count) (screenshot task20-13-thumbnail-final.png)"

    # ================= Clean close =================
    [void](Clean-Close 'launch1')
    $proc = $null
    $hubFinal = (Read-JsonRetry $HubPath 15).Json
    $finalDesc = @()
    if ($null -ne $hubFinal) {
        foreach ($im in @($hubFinal.images)) {
            $ds = $null; $p = $im.PSObject.Properties['defaultScreen']; if ($null -ne $p) { $ds = $p.Value }
            $finalDesc += "hash=$($im.hash) screens=$($im.screens) tp=$($im.timesPlayed) defaultScreen=$ds"
        }
    }
    $note += "afterCloseDiskImages=$(if ($null -ne $hubFinal) { @($hubFinal.images).Count } else { 'unreadable' }) [$($finalDesc -join '; ')] copyOpenAtTimestampFinal=$(Get-SettingToggle $TestSettings 'openAtTimestamp') copyPreferredFinal=[$(Get-CopyPreferred)]"
    $summaryExtra['finalDiskImages'] = ($finalDesc -join '; ')
    Log-Step 'clean-close' 'PASS' "clean X exit after all legs"

    $coreGates = @($gateInputDirs, $gateScreens, $gateFilmActivate, $gatePan, $gateAspect, $gateCtrlShift, $gateSeekOn, $gateToggleOff, $gateSeekOff, $gateThumbFinal)
    $corePass = ($coreGates -notcontains 'FAIL') -and ($coreGates -notcontains 'FAIL-DEAD') -and ($coreGates -notcontains 'SKIP-ENV')
    $pass = $corePass
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task20-99-failure.png') }
    } catch {}
    try { $null = Dump-UIA 'failure' } catch {}
    $note += "EXCEPTION: $_"
    Log-Step 'journey-exception' 'FAIL' "$_"
    $pass = $false
    $corePass = $false
} finally {
    $env:PORTABLE_EXECUTABLE_DIR = $prevPortable
    if ($null -eq $prevFilmTrace) { Remove-Item Env:VHA_FILM_TRACE -ErrorAction SilentlyContinue } else { $env:VHA_FILM_TRACE = $prevFilmTrace }
    try {
        foreach ($h in @($script:PlayerHandles)) {
            if ($h -ne 0) { [void][Win32T20]::PostMessage([IntPtr]$h, 0x0010, 0, [IntPtr]::Zero) }
        }
    } catch {}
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
    journey = 'task20-seek-scrub'
    pass = $pass
    corePass = $corePass
    gates = ($gateResults -join '; ')
    gateInputDirs = $gateInputDirs
    gateScreens = $gateScreens
    gateFilmActivate = $gateFilmActivate
    gatePan = $gatePan
    gateAspect = $gateAspect
    gateCtrlShift = $gateCtrlShift
    gateSeekOn = $gateSeekOn
    gateToggleOff = $gateToggleOff
    gateSeekOff = $gateSeekOff
    gateThumbFinal = $gateThumbFinal
    vlcPath = $summaryExtra['vlcPath']
    panDiffPct = $summaryExtra['panDiffPct']
    panDiffLM = $summaryExtra['panDiffLM']
    panDiffMR = $summaryExtra['panDiffMR']
    seamLeft = $summaryExtra['seamLeft']
    seamMid = $summaryExtra['seamMid']
    seamRight = $summaryExtra['seamRight']
    endpointAsset = $summaryExtra['endpointAsset']
    rowWidthCssEst = $summaryExtra['rowWidthCssEst']
    rowWidthCssEstCs = $summaryExtra['rowWidthCssEstCs']
    expectedMeasured = $summaryExtra['expectedMeasured']
    expectedFallback = $summaryExtra['expectedFallback']
    csPoint1Disk = $summaryExtra['csPoint1Disk']
    expectedMeasured2 = $summaryExtra['expectedMeasured2']
    expectedFallback2 = $summaryExtra['expectedFallback2']
    csPoint2Disk = $summaryExtra['csPoint2Disk']
    filmTraceLines = $summaryExtra['filmTraceLines']
    filmTraceOk = $summaryExtra['filmTraceOk']
    filmTraceBestWidth = $summaryExtra['filmTraceBestWidth']
    filmTraceBestDeltaCss = $summaryExtra['filmTraceBestDeltaCss']
    filmTraceSample = $summaryExtra['filmTraceSample']
    actualDefaultScreen = $summaryExtra['actualDefaultScreen']
    seekOnWindow = $summaryExtra['seekOnWindow']
    seekOnCmdline = $summaryExtra['seekOnCmdline']
    seekOnTp = $summaryExtra['seekOnTp']
    seekOnAim = $summaryExtra['seekOnAim']
    toggleOffHow = $summaryExtra['toggleOffHow']
    seekOffWindow = $summaryExtra['seekOffWindow']
    seekOffCmdline = $summaryExtra['seekOffCmdline']
    seekOffTp = $summaryExtra['seekOffTp']
    seekOffAim = $summaryExtra['seekOffAim']
    copyOpenAtTimestampAfterSeed = $summaryExtra['copyOpenAtTimestampAfterSeed']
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
Write-Output "SUMMARY pass=$pass corePass=$corePass guardOk=$guardOk spikeFinalOk=$spikeFinalOk gatePan=$gatePan gateAspect=$gateAspect gateCtrlShift=$gateCtrlShift gateSeekOn=$gateSeekOn gateToggleOff=$gateToggleOff gateSeekOff=$gateSeekOff"
Write-Output "GATES:"
foreach ($g in $gateResults) { Write-Output "  $g" }
if ($pass) { exit 0 } else { exit 1 }
