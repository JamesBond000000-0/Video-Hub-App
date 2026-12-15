# Task 18 (Phase 3 slice 10): GUI verification of the Full view
# (toolbar + Ctrl+3 activation, per-item stacked filmstrip rows vs
# disk `screens`, scroll to the second item, plain-click selection,
# Ctrl+Shift+click on the SECOND strip row setting defaultScreen,
# dblclick open, return-to-Thumbnail regression) on throwaway
# fixture COPIES.
#
# Fixture: a wizard-created hub from COPIES of the two designated
# dioxus-spike-videos mp4s placed FLAT in a fresh temp source dir.
# The spike folder itself is only LISTED and READ (copied); listing
# (exactly 2 mp4s + 0 jpg) and per-file SHA-256 asserted before/
# after. The app runs against a fresh temp portable settings COPY
# via PORTABLE_EXECUTABLE_DIR. The wizard screenshot settings in
# that settings COPY (wizardOptions.isFixedNumberOfScreenshots /
# ssConstant / ssVariable, recorded into the notes) determine each
# item's `screens` at import; this script does NOT hardcode the
# expected screen counts -- after the wizard import it READS each
# copy-hub image's `screens` from the copy .vha2 on disk and derives
# the expected strip rows from the home.rs constants (below).
#
# Full-view constants (home.rs, read by the script author; the test
# `full_constants_and_per_row_derivation` pins the same values):
#   FULL_GALLERY_W = 1000px (assumed gallery width; the shell has
#     no measured-width mechanism -- spec-recorded deviation)
#   FULL_IMG_H     = 140px  (strip image height)
#   FULL_ROW_PAD   = 30px   (text allowance)
#   per_row        = floor(1000 / (140 * 16/9)) = floor(4.017..) = 4
#   strip width    = per_row * (140 * 16/9) = 995.555..px
#   rows(screens)  = ceil(max(screens, 1) / per_row)
#   block height   = rows * 140 + 30
#   thumb index    = strip_row * per_row + floor(frac_x * per_row),
#     clamped to screens-1 (frac_x = click x / strip width from the
#     strip's left edge)
#
# Journey (single launch, core gates recorded PASS/FAIL honestly;
# infrastructure failures throw):
#   wizard hub (2 items) -> Thumbnail baseline -> activate Full via
#   the toolbar button (bold-ratio + titles) -> fall back to
#   Thumbnail via toolbar, then Ctrl+3 via keybd_event (bold-ratio
#   dispatch proof) -> per item: observed strip-row count == 
#   ceil(screens/4) from the copy .vha2, proven by UIA heights
#   (the strip divs are absent from the AX tree -- run-2 dump:
#   heart->title distance ~= rows*140 CSS and title-to-title
#   delta ~= rows*140+30 CSS, both DPI-scaled from physical px;
#   any observed ~140px bands are also counted when present) ->
#   wheel scroll reaches the second item (inner container wheel
#   + outer document wheel + AX ScrollIntoView) -> 
#   reaches the second item -> plain click on each item's strip
#   selects it (details pane fileName) -> Ctrl+Shift+click (keybd
#   held across a real mouse click, task17 precedent) on strip
#   row 1 (the SECOND strip row) of an item with screens > per_row
#   => copy .vha2 defaultScreen == the exact thumb index the click
#   coordinates imply (column chosen from the x fraction, recorded)
#   -> dblclick a strip opens the item (disk timesPlayed increment
#   and/or a launched player window, which is closed again; the
#   dblclick target is a designated COPY only) -> back to
#   Thumbnail (grid intact). Clean X exit; guarded SHAs asserted.
# Eyeball observations (recorded PASS/FAIL, NON-FATAL when cosmetic
# only -- excluded from corePass; screenshots in task18-out/):
#   obs-fixed-width-clipping: the fixed 995.56px strips vs the
#     visible scroll-container width on this window size.
#   obs-title-clipping-selected: the selected block's title text
#     (18px line box, 12px font) for descender clipping.
# Originals guarded: the guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; the path
# used is logged) must keep SHA-256 2BBF4BD6...04B, and its
# portable/settings.json must stay 49386FF0...24F.
# Downloads\aniota is never opened or scanned.
# Evidence (JSONL + screenshots + UIA dumps) -> task18-out/
# (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnStats    = JP @(0x7D71,0x8A08)
$BtnThumb    = JP @(0x30B5,0x30E0,0x30CD,0x30A4,0x30EB)
$BtnFilm     = JP @(0x30D5,0x30A3,0x30EB,0x30E0,0x30B9,0x30C8,0x30EA,0x30C3,0x30D7)
$FavWord     = JP @(0x304A,0x6C17,0x306B,0x5165,0x308A)
$BtnClips    = JP @(0x30AF,0x30EA,0x30C3,0x30D7)
$BtnFiles    = JP @(0x30C6,0x30AD,0x30B9,0x30C8,0x8868,0x793A)
$BtnFull     = JP @(0x5168,0x753B,0x9762)
$DetailsHead = JP @(0x8A73,0x7D30)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$NeedleGrid2 = 'rendering 0..2 of 2'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$KnownSettingsSha = '49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F'
$SpikeDir    = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubName     = 'dioxus task18 hub'

# home.rs Full constants (see header derivation).
$FULL_GALLERY_W = 1000.0
$FULL_IMG_H = 140.0
$FULL_ROW_PAD = 30.0
$PerRow = [int][Math]::Max(1, [Math]::Floor($FULL_GALLERY_W / ($FULL_IMG_H * 16.0 / 9.0)))
$StripW = $PerRow * ($FULL_IMG_H * 16.0 / 9.0)

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task18-out'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-task18-src'
$HubOut   = Join-Path $env:TEMP 'opencode\dioxus-task18-hub-out'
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
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task18-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task18-full-view-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT18 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T18 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT18 rect);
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
$script:DpiScale = 1.0
$script:BaseInactiveThumb = $null
$script:BaseInactiveFull = $null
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
    # Eyeball observations: recorded like gates but excluded from
    # corePass (cosmetic-only failures are non-fatal by controller
    # instruction).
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
    $r = New-Object RECT18
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T18]::GetWindowRect($script:Hwnd, [ref]$r) }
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
        if ([Win32T18]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T18]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T18]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T18]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T18]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-DoubleClick([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T18]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [Win32T18]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 140
    [Win32T18]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [Win32T18]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-WheelAt([int]$x, [int]$y, [int]$notches) {
    # Signed notches: positive = down (task14 dwData precedent).
    Ensure-Foreground
    Mouse-Move $x $y
    Start-Sleep -Milliseconds 200
    for ($i = 0; $i -lt [Math]::Abs($notches); $i++) {
        # Wheel delta in the high word of dwData: down = -120
        # (0xFF88 as unsigned), up = +120 (task14 precedent; the
        # [uint16](-120) cast throws in PS, hence the literal).
        $dwData = if ($notches -ge 0) { [uint32](65416 * 65536) } else { [uint32](120 * 65536) }
        [Win32T18]::mouse_event(0x0800, 0, 0, $dwData, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 150
    }
    Start-Sleep -Milliseconds 500
}
function Key-Down([byte]$vk) { [Win32T18]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T18]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Chord-Press([byte]$vk) {
    # Ctrl+<vk> via keybd_event (task14 precedent).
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
function Chord-Mouse-Click([int]$x, [int]$y) {
    # Ctrl+Shift held via keybd_event across a real mouse click
    # (task17 precedent, proven to deliver Modifiers CONTROL|SHIFT
    # to the webview click handler).
    Ensure-Foreground
    Mouse-Move $x $y
    Start-Sleep -Milliseconds 600
    Key-Down 0x11
    Start-Sleep -Milliseconds 150
    Key-Down 0x10
    Start-Sleep -Milliseconds 150
    [Win32T18]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 120
    [Win32T18]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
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
    # Dioxus rerenders churn UIA elements; retry with a fresh root on
    # stale-element Invoke failures (task15 precedent).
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
        if ($null -ne $dlg2) { [void][Win32T18]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
    $r = New-Object RECT18
    [void][Win32T18]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T18]::SetForegroundWindow($h)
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
    $visibleAtMax = [Win32T18]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T18]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T18]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
    }
    $wr = Get-WindowRectSafe
    $note += "launchMaximize visibleBefore=$visibleAtMax rect=$($wr.Left),$($wr.Top)-$($wr.Right),$($wr.Bottom)"
    # DPI scale (CSS px -> physical px in UIA/screenshot coords):
    # WebView2 AX rects and screenshots are physical pixels; at
    # 125% scaling a 140px CSS strip row is 175 physical px. The
    # script process is DPI-unaware (Graphics.FromHwnd reports
    # 96; a screenshot taken before the app is foreground also
    # carries 96 -- run 5), so measure AFTER maximize/foreground
    # from a screenshot bitmap's DPI metadata (120 here), with
    # GetDpiForSystem as an independent cross-check.
    $dpiSys = -1; $dpiPng = -1; $dpiGfx = -1
    try { $dpiSys = [double][Win32T18]::GetDpiForSystem() } catch {}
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
function Expected-Rows([long]$screens) {
    $s = [Math]::Max([long]1, $screens)
    return [int][Math]::Ceiling($s / $PerRow)
}
function Expected-Height([long]$screens) { return (Expected-Rows $screens) * $FULL_IMG_H + $FULL_ROW_PAD }
# ---- grid / view-mode observation helpers ----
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
function Title-Matches([string]$actual, [string]$expected) {
    $a = $actual.TrimEnd([char]0x2026).Trim()
    $e = $expected.Trim()
    if ($a -eq $e) { return $true }
    if ($a.Length -ge 8 -and $e.StartsWith($a)) { return $true }
    if ($e.Length -ge 8 -and $a.StartsWith($e)) { return $true }
    return $false
}
function Get-BoldRatios {
    # Active view-mode button is bold (task14 method): ratio of
    # pixels far from the button's dominant (mode) colour, sampled
    # over the whole button rect in one fresh screenshot.
    Ensure-Foreground
    Start-Sleep -Milliseconds 250
    $tmp = Join-Path $OutDir ("bold-" + [guid]::NewGuid().ToString('N') + ".png")
    Save-FullScreenshot $tmp
    $bmp = [System.Drawing.Bitmap]::FromFile($tmp)
    $result = @{}
    try {
        $pairs = @(@('thumb', $BtnThumb), @('film', $BtnFilm), @('clips', $BtnClips), @('files', $BtnFiles), @('full', $BtnFull))
        $root = Get-Root
        foreach ($pair in $pairs) {
            $btns = @(Find-ButtonsByName $root $pair[1])
            if ($btns.Count -lt 1) { $result[$pair[0]] = -1.0; continue }
            $r = $btns[0].Current.BoundingRectangle
            $x0 = [Math]::Max(0, [int]$r.X + 2); $y0 = [Math]::Max(0, [int]$r.Y + 2)
            $x1 = [Math]::Min($bmp.Width - 1, [int]($r.X + $r.Width - 2))
            $y1 = [Math]::Min($bmp.Height - 1, [int]($r.Y + $r.Height - 2))
            if ($x1 -le $x0 -or $y1 -le $y0) { $result[$pair[0]] = -1.0; continue }
            $counts = @{}
            $samples = @()
            for ($y = $y0; $y -le $y1; $y += 2) {
                for ($x = $x0; $x -le $x1; $x += 2) {
                    $p = $bmp.GetPixel($x, $y)
                    $samples += $p
                    $key = "$($p.R),$($p.G),$($p.B)"
                    if ($counts.ContainsKey($key)) { $counts[$key] += 1 } else { $counts[$key] = 1 }
                }
            }
            if ($samples.Count -eq 0) { $result[$pair[0]] = -1.0; continue }
            $bgKey = ($counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1).Key
            $bgParts = $bgKey -split ','
            $diff = 0
            foreach ($p in $samples) {
                if (([Math]::Abs($p.R - [int]$bgParts[0]) + [Math]::Abs($p.G - [int]$bgParts[1]) + [Math]::Abs($p.B - [int]$bgParts[2])) -gt 90) { $diff += 1 }
            }
            $result[$pair[0]] = [Math]::Round($diff / $samples.Count, 4)
        }
    } finally {
        $bmp.Dispose()
        Remove-Item $tmp -Force -ErrorAction SilentlyContinue
    }
    return $result
}
function Get-ActiveModeBest {
    # Cross-button argmax is flawed for thumb-vs-full (run 2/3
    # data: inactive Full ratio ~= active Thumbnail ratio because
    # the labels' glyph densities differ). Once both inactive
    # baselines are calibrated from known states (initial
    # Thumbnail, post-toolbar Full), decide by per-button delta
    # over the inactive baseline. Before calibration, raw argmax
    # (margins are huge for the toolbar-Full wait that precedes
    # calibration).
    $b = Get-BoldRatios
    $scoreThumb = $null; $scoreFull = $null
    if ($null -ne $script:BaseInactiveThumb -and $b.ContainsKey('thumb') -and [double]$b['thumb'] -ge 0) { $scoreThumb = [double]$b['thumb'] - [double]$script:BaseInactiveThumb }
    if ($null -ne $script:BaseInactiveFull -and $b.ContainsKey('full') -and [double]$b['full'] -ge 0) { $scoreFull = [double]$b['full'] - [double]$script:BaseInactiveFull }
    if ($null -ne $scoreThumb -and $null -ne $scoreFull) {
        $bestC = if ($scoreThumb -ge $scoreFull) { 'thumb' } else { 'full' }
        return @{ Best = $bestC; Ratios = $b; ScoreThumb = [Math]::Round($scoreThumb, 4); ScoreFull = [Math]::Round($scoreFull, 4); Calibrated = $true }
    }
    $best = 'unknown'; $bestVal = -1.0
    foreach ($k in @('thumb', 'film', 'clips', 'files', 'full')) {
        if ($b.ContainsKey($k) -and [double]$b[$k] -gt $bestVal) { $bestVal = [double]$b[$k]; $best = $k }
    }
    return @{ Best = $best; Ratios = $b; ScoreThumb = $scoreThumb; ScoreFull = $scoreFull; Calibrated = $false }
}
function Wait-ActiveMode([string]$want, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $last = Get-ActiveModeBest
    while ((Get-Date) -lt $deadline) {
        if ($last.Best -eq $want) { return @{ Ok = $true; Best = $last.Best; Ratios = $last.Ratios; ScoreThumb = $last.ScoreThumb; ScoreFull = $last.ScoreFull; Calibrated = $last.Calibrated } }
        Start-Sleep -Milliseconds 700
        $last = Get-ActiveModeBest
    }
    return @{ Ok = ($last.Best -eq $want); Best = $last.Best; Ratios = $last.Ratios; ScoreThumb = $last.ScoreThumb; ScoreFull = $last.ScoreFull; Calibrated = $last.Calibrated }
}
function Format-Ratios($ratios) {
    $parts = @()
    foreach ($k in @('thumb', 'film', 'clips', 'files', 'full')) {
        $v = if ($ratios.ContainsKey($k)) { $ratios[$k] } else { '?' }
        $parts += "$k=$v"
    }
    return ($parts -join '|')
}
# ---- Full geometry observation ----
function Get-FullGeometry($diskItems, $expectedTitles) {
    # One fresh UIA snapshot: title texts matched to disk items,
    # wide ~140px-tall strip bands assigned per item (bands are the
    # strip divs when UIA exposes them), and the scroll container.
    $root = Get-Root
    $items = @()
    $bandsAll = @()
    $container = $null
    $win = $null
    if ($null -eq $root) { return @{ Items = $items; BandsAll = $bandsAll; Container = $container; Win = $win; Client = $null; DetailsHeadX = -1; HeartsAll = @() } }
    $wrU = $root.Current.BoundingRectangle
    $win = @{ X = [int]$wrU.X; Y = [int]$wrU.Y; W = [int]$wrU.Width; H = [int]$wrU.Height }
    $gridRightLimit = $win.X + $win.W * 0.80
    $titles = @()
    $bandsRaw = @()
    $heartsRaw = @()
    $client = $null
    $detailsHeadX = -1
    $contCands = @()
    foreach ($el in (Get-AllElements $root)) {
        try {
            $ct = $el.Current.ControlType.ProgrammaticName
            $n = "$($el.Current.Name)"
            $r = $el.Current.BoundingRectangle
            if ($r.Width -le 0 -or $r.Height -le 0) { continue }
            $cx = $r.X + $r.Width / 2; $cy = $r.Y + $r.Height / 2
            if ($ct -eq 'ControlType.Document' -and $null -eq $client -and $r.Width -ge 800) {
                $client = @{ X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height }
            }
            if ($ct -eq 'ControlType.Text' -and $n -eq $DetailsHead -and $detailsHeadX -lt 0) {
                $detailsHeadX = [int]$r.X
            }
            # NOTE: no global cy/cx continue here (run 3: hearts
            # scrolled above the fold were dropped by a cy filter,
            # breaking heart-derived click points). Each branch
            # applies its own visibility filter below.
            if ($ct -eq 'ControlType.Text' -and $r.Width -ge 40 -and $r.Height -ge 12 -and $r.Height -le 34 -and $cy -gt ($win.Y + 30) -and $cx -lt $gridRightLimit) {
                foreach ($exp in $expectedTitles) {
                    if (Title-Matches $n "$($exp.Title)") {
                        $titles += [pscustomobject]@{ DiskIndex = $exp.DiskIndex; Name = $n; X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height; Cx = [int]$cx; Cy = [int]$cy; El = $el }
                        break
                    }
                }
            }
            if ($ct -ne 'ControlType.Text' -and $ct -ne 'ControlType.Button' -and $ct -ne 'ControlType.Edit') {
                if ($r.Width -ge 400 -and $r.Height -ge 120 -and $r.Height -le 160 -and $cy -gt ($win.Y + 150) -and $cx -lt $gridRightLimit) {
                    $bandsRaw += [pscustomobject]@{ Ct = $ct; Name = $n; X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height; Cx = [int]$cx; Cy = [int]$cy }
                }
            }
            if ($ct -eq 'ControlType.Button' -and $n.Contains($FavWord) -and $cx -lt ($win.X + $win.W * 0.72)) {
                $heartsRaw += [pscustomobject]@{ Name = $n; X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height; Cx = [int]$cx; Cy = [int]$cy; El = $el }
            }
            if ($r.Width -ge 400 -and $r.Height -ge 800 -and $r.Height -le 920 -and $r.X -lt ($win.X + 250) -and $cy -gt ($win.Y + 150) -and $cx -lt $gridRightLimit) {
                $contCands += [pscustomobject]@{ Ct = $ct; Name = $n; X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height }
            }
        } catch {}
    }
    # Dedupe bands by (Y,X) proximity, keeping the widest rect.
    $sortedRaw = @($bandsRaw | Sort-Object Y, X)
    foreach ($b in $sortedRaw) {
        $found = $null
        foreach ($g in $bandsAll) {
            if ([Math]::Abs($b.Y - $g.Y) -le 6 -and [Math]::Abs($b.X - $g.X) -le 24) { $found = $g; break }
        }
        if ($null -ne $found) {
            if ($b.W -gt $found.W) {
                $found.X = $b.X; $found.Y = $b.Y; $found.W = $b.W; $found.H = $b.H; $found.Cx = $b.Cx; $found.Cy = $b.Cy; $found.Ct = $b.Ct
            }
        } else { $bandsAll += $b }
    }
    $bandsAll = @($bandsAll | Sort-Object Y, X)
    $heartsSorted = @($heartsRaw | Sort-Object Y, X)
    if ($contCands.Count -ge 1) {
        $c = @($contCands | Sort-Object Y, X)[0]
        $container = @{ X = $c.X; Y = $c.Y; W = $c.W; H = $c.H; Ct = $c.Ct }
    }
    # One entry per matched title (first by Y per disk item), in
    # display (Y) order; bands assigned between successive titles.
    $byDisk = @{}
    foreach ($t in @($titles | Sort-Object Y, X)) {
        if (-not $byDisk.ContainsKey($t.DiskIndex)) { $byDisk[$t.DiskIndex] = $t }
    }
    $ordered = @($byDisk.Values | Sort-Object Y, X)
    $prevBottom = -1000000000
    for ($i = 0; $i -lt $ordered.Count; $i++) {
        $t = $ordered[$i]
        $itemBands = @()
        foreach ($b in $bandsAll) {
            if (($b.Y + $b.H) -le ($t.Y + 3) -and $b.Y -ge ($prevBottom - 3)) { $itemBands += $b }
        }
        $heartFor = $null
        foreach ($hrt in $heartsSorted) {
            if ($hrt.Y -ge ($prevBottom - 3) -and $hrt.Y -lt $t.Y) { $heartFor = $hrt; break }
        }
        $diskItem = $diskItems[[int]$t.DiskIndex]
        $items += @{
            DiskIndex = [int]$t.DiskIndex; Disk = $diskItem; TitleName = $t.Name
            TitleRect = @{ X = $t.X; Y = $t.Y; W = $t.W; H = $t.H; Cx = $t.Cx; Cy = $t.Cy }
            TitleEl = $t.El; Bands = @($itemBands)
            Heart = if ($null -ne $heartFor) { @{ X = $heartFor.X; Y = $heartFor.Y; W = $heartFor.W; H = $heartFor.H; Cx = $heartFor.Cx; Cy = $heartFor.Cy; El = $heartFor.El } } else { $null }
        }
        $prevBottom = $t.Y + $t.H
    }
    if ($null -eq $client) { $client = $win }
    return @{ Items = $items; BandsAll = @($bandsAll); Container = $container; Win = $win; Client = $client; DetailsHeadX = $detailsHeadX; HeartsAll = @($heartsSorted) }
}
function Find-GeomItem($geom, [int]$diskIndex) {
    foreach ($it in @($geom.Items)) { if ([int]$it.DiskIndex -eq $diskIndex) { return $it } }
    return $null
}
function Get-StripPoint($geomItem, $diskItem, [int]$row, [double]$fracX) {
    # Click point (physical px) on strip `row` at horizontal
    # fraction fracX (CSS fraction) of the fixed strip width from
    # the strip's left edge. Primary derivation uses the item's
    # heart button UIA rect (run 2 dump: the strip divs and the
    # wrapper/scroll container are absent from the AX tree, while
    # the heart button and title text are present): the heart is
    # absolutely positioned at left:4px/top:4px of the wrapper
    # padding box, and the strips flow at border+4px padding, so
    # stripLeft ~= heart.X and stripRow0Top ~= heart.Y (both in
    # physical px; CSS lengths scale by DpiScale). Fallbacks: an
    # observed UIA band rect if one ever appears, else title-text
    # derivation (title text top sits ~2 CSS px below the title
    # div top, which is directly under the last strip row).
    $scale = [double]$script:DpiScale
    $screens = [long]$diskItem.screens
    $rows = Expected-Rows $screens
    $bands = @($geomItem.Bands)
    if ($row -lt $bands.Count) {
        $b = $bands[$row]
        return @{
            X = [int]($b.X + $fracX * $StripW * $scale); Y = [int]($b.Y + $b.H / 2)
            StripLeft = [int]$b.X; StripTop = [int]$b.Y; StripWpx = [int]$b.W; StripHpx = [int]$b.H
            Source = "uia-band(row=$row ct=$($b.Ct) scale=$scale)"
        }
    }
    $heart = $geomItem.Heart
    if ($null -ne $heart) {
        $stripTop = [int]($heart.Y + $row * $FULL_IMG_H * $scale)
        return @{
            X = [int]($heart.X + $fracX * $StripW * $scale); Y = [int]($stripTop + ($FULL_IMG_H / 2) * $scale)
            StripLeft = [int]$heart.X; StripTop = $stripTop; StripWpx = [int]($StripW * $scale); StripHpx = [int]($FULL_IMG_H * $scale)
            Source = "heart-derived(row=$row heart=$($heart.X),$($heart.Y) scale=$scale)"
        }
    }
    $tr = $geomItem.TitleRect
    $stripTop0 = [int]($tr.Y - ($rows * $FULL_IMG_H + 2) * $scale)
    return @{
        X = [int]($tr.X + $fracX * $StripW * $scale); Y = [int]($stripTop0 + ($row * $FULL_IMG_H + $FULL_IMG_H / 2) * $scale)
        StripLeft = [int]$tr.X; StripTop = [int]($stripTop0 + $row * $FULL_IMG_H * $scale); StripWpx = [int]($StripW * $scale); StripHpx = [int]($FULL_IMG_H * $scale)
        Source = "title-derived(row=$row rows=$rows scale=$scale)"
    }
}
function Ensure-FullItemVisible($diskItems, $expectedTitles, [int]$diskIndex, [string]$mode = 'point0') {
    # Scroll (inner container wheel + outer document wheel over
    # the details/filter area, plus one AX ScrollIntoView attempt)
    # until the mode's required Y lies within the client rect:
    #   point0: strip row 0 centre (heart-derived select/dblclick)
    #   point1: strip row 1 centre (Ctrl+Shift leg)
    #   title:  title centre with crop margins (scroll gate, crop)
    # A single-point criterion is used (runs 4-5: requiring heart
    # AND title on screen oscillated with the coarse wheel steps,
    # ~750 physical px per inner1+outer2 pair, while the valid
    # both-visible window was only ~410px tall). UIA rects here
    # are physical px and report layout positions even below the
    # fold, so visibility is judged against the Document client
    # rect. Returns a detail string.
    $detail = @()
    $scaleE = [double]$script:DpiScale
    for ($try = 0; $try -lt 10; $try++) {
        $geomE = Get-FullGeometry $diskItems $expectedTitles
        $giE = Find-GeomItem $geomE $diskIndex
        $cli = $geomE.Client
        if ($null -eq $giE -or $null -eq $cli) {
            $wrE = Get-WindowRectSafe
            Mouse-WheelAt ([int]($wrE.Left + 400)) ([int]($wrE.Bottom - 90)) 2
            $detail += "try$try notfound-innerDown2"
            Start-Sleep -Milliseconds 600
            continue
        }
        $reqY = -999999
        if ($mode -eq 'point0' -and $null -ne $giE.Heart) { $reqY = [int]($giE.Heart.Y + 70 * $scaleE) }
        elseif ($mode -eq 'point1' -and $null -ne $giE.Heart) { $reqY = [int]($giE.Heart.Y + 210 * $scaleE) }
        elseif ($mode -eq 'title') { $reqY = [int]$giE.TitleRect.Cy }
        else { $reqY = [int]$giE.TitleRect.Cy }
        $margin = if ($mode -eq 'title') { 40 } else { 15 }
        $topLim = [int]$cli.Y + $margin; $botLim = [int]$cli.Y + $cli.H - $margin
        if ($reqY -ge $topLim -and $reqY -le $botLim) {
            $detail += "visible try$try mode=$mode reqY=$reqY clientY=$($cli.Y) clientH=$($cli.H) heartY=$(if ($null -ne $giE.Heart) { $giE.Heart.Y } else { '?' }) titleCy=$($giE.TitleRect.Cy)"
            return ($detail -join '|')
        }
        if ($try -eq 0) {
            # ScrollIntoView on the HEART (block top) for point
            # modes, on the TITLE for title mode.
            if ($mode -eq 'title') {
                $targetEl = $giE.TitleEl
            } else {
                $targetEl = if ($null -ne $giE.Heart -and $null -ne $giE.Heart.El) { $giE.Heart.El } else { $giE.TitleEl }
            }
            $scE = Scroll-IntoView $targetEl
            $detail += "try$try scrollIntoView($scE) mode=$mode reqY=$reqY"
            Start-Sleep -Milliseconds 800
            continue
        }
        $wrE = Get-WindowRectSafe
        $innerX = [int]($wrE.Left + 400); $innerY = [int]($wrE.Bottom - 90)
        $outerX = [int]($cli.X + $cli.W - 180); $outerY = [int]($cli.Y + 250)
        $below = ($reqY -gt $botLim)
        $dist = if ($below) { $reqY - $botLim } else { $topLim - $reqY }
        $outerN = if ($dist -gt 400) { 2 } else { 1 }
        if ($below) {
            Mouse-WheelAt $innerX $innerY 1
            Mouse-WheelAt $outerX $outerY $outerN
            $detail += "try$try below mode=$mode reqY=$reqY dist=$dist innerDown1 outerDown$outerN"
        } else {
            Mouse-WheelAt $innerX $innerY (-1)
            Mouse-WheelAt $outerX $outerY (-$outerN)
            $detail += "try$try above mode=$mode reqY=$reqY dist=$dist innerUp1 outerUp$outerN"
        }
        Start-Sleep -Milliseconds 700
    }
    return "NOTVISIBLE(mode=$mode): $($detail -join '|')"
}
function Save-TitleCrop([string]$path, $rect) {
    # 3x zoom crop around a title rect (expanded), for eyeballing
    # descender clipping in the selected state.
    $tmp = Join-Path $OutDir ("crop-src-" + [guid]::NewGuid().ToString('N') + ".png")
    Save-FullScreenshot $tmp
    $bmp = [System.Drawing.Bitmap]::FromFile($tmp)
    try {
        $x0 = [Math]::Max(0, [int]$rect.X - 8); $y0 = [Math]::Max(0, [int]$rect.Y - 14)
        $w = [Math]::Min($bmp.Width - $x0, [int]$rect.W + 16); $h = [Math]::Min($bmp.Height - $y0, [int]$rect.H + 28)
        if ($w -le 0 -or $h -le 0) { return "crop-empty" }
        $zoom = New-Object System.Drawing.Bitmap ([int]($w * 3)), ([int]($h * 3))
        $g = [System.Drawing.Graphics]::FromImage($zoom)
        $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
        $src = New-Object System.Drawing.Rectangle $x0, $y0, $w, $h
        $dst = New-Object System.Drawing.Rectangle 0, 0, ([int]($w * 3)), ([int]($h * 3))
        $g.DrawImage($bmp, $dst, $src, [System.Drawing.GraphicsUnit]::Pixel)
        $zoom.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $zoom.Dispose()
        # Dark-pixel count in the bottom 2 rows of the title rect
        # (descenders touching the box edge => clipping risk).
        $darkBottom = 0; $darkAll = 0
        for ($y = [int]$rect.Y; $y -lt ([int]$rect.Y + [int]$rect.H); $y++) {
            for ($x = [int]$rect.X; $x -lt ([int]$rect.X + [int]$rect.W); $x++) {
                if ($x -lt 0 -or $y -lt 0 -or $x -ge $bmp.Width -or $y -ge $bmp.Height) { continue }
                $p = $bmp.GetPixel($x, $y)
                if (($p.R + $p.G + $p.B) -lt 350) {
                    $darkAll += 1
                    if ($y -ge ([int]$rect.Y + [int]$rect.H - 2)) { $darkBottom += 1 }
                }
            }
        }
        return "crop=$path darkAll=$darkAll darkBottom2Rows=$darkBottom"
    } finally {
        $bmp.Dispose()
        Remove-Item $tmp -Force -ErrorAction SilentlyContinue
    }
}
function Close-NewPlayerWindows($handlesBefore) {
    # Close top-level windows that appeared after $handlesBefore
    # (the default player launched by dblclick on a designated
    # copy). WM_CLOSE first; if a window survives, CloseMainWindow
    # on its process; last resort Stop-Process on that pid only
    # (never the app pid, never shell/dev tools). Every step is
    # recorded. Returns detail string.
    $detail = @()
    $newWins = @()
    foreach ($w in (Get-TopLevelWindows)) {
        if ($handlesBefore -notcontains $w.Handle -and $w.Handle -ne $script:Hwnd) { $newWins += $w }
    }
    if ($newWins.Count -eq 0) { return "no-new-windows" }
    $script:PlayerHandles = @($newWins | ForEach-Object { $_.Handle })
    foreach ($w in $newWins) {
        $detail += "playerWindow handle=$($w.Handle) pid=$($w.Pid) name=[$($w.Name)] class=[$($w.ClassName)]"
        try { [void][Win32T18]::PostMessage([IntPtr]$w.Handle, 0x0010, 0, [IntPtr]::Zero); $detail += "wm-close-sent(handle=$($w.Handle))" } catch { $detail += "wm-close-err=$($_)" }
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
function Select-FullItem($diskItems, $expectedTitles, [int]$diskIndex, [string]$label) {
    # Plain click on the item's first strip (x offset +180px from
    # the strip's left edge, clear of the heart overlay), retrying
    # with fresh geometry until the details pane shows the item's
    # fileName. Returns detail or $null.
    $diskItem = $diskItems[$diskIndex]
    $fileName = "$($diskItem.fileName)"
    $ens = Ensure-FullItemVisible $diskItems $expectedTitles $diskIndex
    $frac180 = 180.0 / $StripW
    $last = "ensure=[$ens]"
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        $geom = Get-FullGeometry $diskItems $expectedTitles
        $gi = Find-GeomItem $geom $diskIndex
        if ($null -eq $gi) { $last = "attempt$attempt geom-item-missing"; Start-Sleep -Milliseconds 600; continue }
        $pt = Get-StripPoint $gi $diskItem 0 $frac180
        $x = $pt.X
        $y = $pt.Y
        Mouse-Click $x $y
        $last = "attempt$attempt click=$x,$y stripLeft=$($pt.StripLeft) stripTop=$($pt.StripTop) src=$($pt.Source) ensure=[$ens]"
        $hit = Wait-Text (Get-Root) $fileName 8
        if ($null -ne $hit) { return "attempts=$attempt $last detailsFile=[$hit]" }
    }
    $script:note += "selectFullItem $label failed after retries: $last fileName=$fileName"
    return $null
}

$pass = $false
$corePass = $false
$gateInputDirs = 'FAIL-DEAD'
$gateScreens = 'FAIL-DEAD'
$gateFullToolbar = 'FAIL-DEAD'
$gateCtrl3 = 'FAIL-DEAD'
$gateRows0 = 'FAIL-DEAD'
$gateRows1 = 'FAIL-DEAD'
$gateScroll = 'FAIL-DEAD'
$gateSelect0 = 'FAIL-DEAD'
$gateSelect1 = 'FAIL-DEAD'
$gateCtrlShift = 'FAIL-DEAD'
$gateDblClick = 'FAIL-DEAD'
$gateThumbBack = 'FAIL-DEAD'
$obsClipWidth = 'FAIL-DEAD'
$obsTitleClip = 'FAIL-DEAD'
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
    $note += "fullConstants galleryW=$FULL_GALLERY_W imgH=$FULL_IMG_H rowPad=$FULL_ROW_PAD perRow=$PerRow stripW=$([Math]::Round($StripW,3))"

    # ---- spike listing + designated copies BEFORE (listing/reads only) ----
    $spikeMp4s = Assert-SpikeListing 'before'
    $designated = @($spikeMp4s | Where-Object { $_.Name -like 'Jeremy Zucker*' })
    if ($designated.Count -ne 1) { throw "designated spike copy (Jeremy Zucker) not uniquely found: count=$($designated.Count)" }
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

    # Fresh portable settings COPY (app never touches the original).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash)"
    $wizOpts = $null
    try { $wizOpts = (Get-Content $TestSettings -Raw -Encoding UTF8 | ConvertFrom-Json).wizardOptions } catch {}
    $note += "settingsCopyWizardOptions isFixed=$(try{$wizOpts.isFixedNumberOfScreenshots}catch{'?'}) ssConstant=$(try{$wizOpts.ssConstant}catch{'?'}) ssVariable=$(try{$wizOpts.ssVariable}catch{'?'}) screenshotSizeForImport=$(try{$wizOpts.screenshotSizeForImport}catch{'?'}) (these settings-copy values drive the wizard import screens; expectations below are read back from the copy .vha2, not derived from them)"
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutFresh=$HubOut hubPath=$HubPath assetDir=$AssetDir"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch: wizard import =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task18-00-launch.png')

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
    [void][Win32T18]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task18-01-wizard-filled.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $grid2 = $null
    for ($i = 0; $i -lt 240 -and $null -eq $grid2; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $grid2 = Test-TextPresent (Get-Root) $NeedleGrid2 } catch {}
    }
    $note += "gridAfterWizard=[$grid2]"
    if ($null -eq $grid2) { throw "grid with 2 items never appeared after wizard import" }
    # Disk hub must hold exactly the 2 imported videos with screens
    # set (debounced save + background asset extraction).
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
    $note += "filmstripsReady=$filmOk count=$filmCount dir=$filmDir (soft: Full layout does not depend on asset readiness)"
    Save-FullScreenshot (Shot 'task18-02-grid-after-wizard.png')
    $hubNow = (Read-JsonRetry $HubPath 20).Json
    if ($null -eq $hubNow) { throw "copy hub .vha2 not readable after wizard import" }
    $diskItems = @($hubNow.images)
    $imgDesc = @($diskItems | ForEach-Object {
        $ds = $null; $p = $_.PSObject.Properties['defaultScreen']; if ($null -ne $p) { $ds = $p.Value }
        "file=$($_.fileName) hash=$($_.hash) screens=$($_.screens) dur=$($_.duration) clean=[$($_.cleanName)] tp=$($_.timesPlayed) defaultScreen=$ds"
    })
    $note += "diskImages=[$($imgDesc -join '; ')] screenshotSettings=$(try { $hubNow.screenshotSettings | ConvertTo-Json -Compress } catch { '?' })"
    # inputDirs asserted EXACTLY the scenario source dir.
    $dirProps = @($hubNow.inputDirs.PSObject.Properties)
    $p0 = if ($dirProps.Count -ge 1) { "$($dirProps[0].Value.path)" } else { '' }
    $inputDirsOk = ($dirProps.Count -eq 1) -and ($p0.TrimEnd('\') -eq $SrcDir.TrimEnd('\'))
    $gateInputDirs = if ($inputDirsOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'hub-inputdirs-exact' $gateInputDirs "copy hub inputDirs count=$($dirProps.Count) path0=[$p0] expectedExact=[$SrcDir] (wizard-created hub; asserted post-create)"
    Log-Step 'wizard-import' 'PASS' "2 videos imported from temp source copies (flat); filmstripsReady=$filmOk count=$filmCount"

    # Expected titles + Full expectations derived from DISK screens.
    $expectedTitles = @()
    for ($i = 0; $i -lt $diskItems.Count; $i++) {
        $expectedTitles += @{ DiskIndex = $i; Title = (Get-HubTitle $diskItems[$i]) }
    }
    $expectDesc = @()
    $anyOverPerRow = $false
    for ($i = 0; $i -lt $diskItems.Count; $i++) {
        $scr = [long]$diskItems[$i].screens
        if ($scr -gt $PerRow) { $anyOverPerRow = $true }
        $expectDesc += "item$i hash=$($diskItems[$i].hash) screens=$scr expectedRows=$(Expected-Rows $scr) expectedHeight=$(Expected-Height $scr) title=[$($expectedTitles[$i].Title)]"
    }
    $note += "expectations(from copy .vha2 screens; perRow=$PerRow): [$($expectDesc -join '; ')]"
    $gateScreens = if (($diskItems.Count -eq 2) -and $anyOverPerRow) { 'PASS' } else { 'FAIL' }
    Log-Gate 'wizard-screens-derived' $gateScreens "2 disk items with screens read from copy .vha2; at least one screens>per_row($PerRow)=$anyOverPerRow; expectations: [$($expectDesc -join '; ')] (screenshot task18-02-grid-after-wizard.png)"

    # ================= Thumbnail baseline =================
    $vmBase = Get-ActiveModeBest
    $note += "baselineActiveMode best=$($vmBase.Best) ratios=$(Format-Ratios $vmBase.Ratios)"
    if ($vmBase.Ratios.ContainsKey('full') -and [double]$vmBase.Ratios['full'] -ge 0) { $script:BaseInactiveFull = [double]$vmBase.Ratios['full'] }
    $note += "boldCalibration inactiveFull=$($script:BaseInactiveFull) (sampled in known initial Thumbnail state)"
    try { Save-FullScreenshot (Shot 'task18-03-thumbnail-baseline.png') } catch {}

    # ================= Activate Full via toolbar button =================
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnFull)) { throw "Full toolbar button not invoked" }
    $vmFull = Wait-ActiveMode 'full' 15
    $note += "fullToolbarActive best=$($vmFull.Best) ok=$($vmFull.Ok) ratios=$(Format-Ratios $vmFull.Ratios)"
    if ($vmFull.Ratios.ContainsKey('thumb') -and [double]$vmFull.Ratios['thumb'] -ge 0) { $script:BaseInactiveThumb = [double]$vmFull.Ratios['thumb'] }
    $note += "boldCalibration inactiveThumb=$($script:BaseInactiveThumb) (sampled in known Full state; calibrated mode active from here)"
    Start-Sleep -Milliseconds 1200
    try { Save-FullScreenshot (Shot 'task18-04-full-toolbar.png') } catch {}
    try { $null = Dump-UIA 'full-toolbar' } catch {}
    $geomNow = Get-FullGeometry $diskItems $expectedTitles
    $titlesNow = @($geomNow.Items | ForEach-Object { "item$($_.DiskIndex) title=[$($_.TitleName)] rect=$(($_.TitleRect | ConvertTo-Json -Compress)) bands=$(@($_.Bands).Count)" })
    $note += "fullToolbarGeom items=$($geomNow.Items.Count) bandsAll=$(@($geomNow.BandsAll).Count) container=$(($geomNow.Container | ConvertTo-Json -Compress)) win=$(($geomNow.Win | ConvertTo-Json -Compress)) [$($titlesNow -join '; ')]"
    $gateFullToolbar = if ($vmFull.Ok -and $geomNow.Items.Count -ge 1) { 'PASS' } else { 'FAIL' }
    Log-Gate 'full-toolbar-activate' $gateFullToolbar "toolbar button [$BtnFull] invoked; bold-best=$($vmFull.Best) ratios=$(Format-Ratios $vmFull.Ratios); Full titles found=$(@($geomNow.Items).Count) (screenshot task18-04-full-toolbar.png, dump-full-toolbar.txt)"

    # ================= Ctrl+3 dispatch (keybd) =================
    $root = Get-Root
    $thumbInvoked = Invoke-ButtonByName $root $BtnThumb
    $vmThumb = Wait-ActiveMode 'thumb' 15
    $note += "backToThumbBeforeCtrl3 invoked=$thumbInvoked best=$($vmThumb.Best) ratios=$(Format-Ratios $vmThumb.Ratios)"
    # Click the first thumbnail tile (focus body/grid), then Ctrl+3.
    $tileClicked = 'no-tile'
    try {
        $root2 = Get-Root
        $wrU2 = $root2.Current.BoundingRectangle
        foreach ($img in (Get-ElementsByType $root2 'ControlType.Image')) {
            try {
                $r = $img.Current.BoundingRectangle
                $cx = $r.X + $r.Width / 2; $cy = $r.Y + $r.Height / 2
                if ($r.Width -ge 100 -and $r.Height -ge 60 -and $cy -gt ($wrU2.Y + 150) -and $cx -lt ($wrU2.X + $wrU2.Width * 0.75)) {
                    Mouse-Click ([int]$cx) ([int]$cy)
                    $tileClicked = "tileClick=$([int]$cx),$([int]$cy) rect=$(($r | ConvertTo-Json -Compress))"
                    break
                }
            } catch {}
        }
    } catch { $tileClicked = "tile-click-err=$($_)" }
    $note += "ctrl3PreFocus $tileClicked"
    Chord-Press 0x33
    $vmCtrl3 = Wait-ActiveMode 'full' 15
    $note += "ctrl3Active best=$($vmCtrl3.Best) ok=$($vmCtrl3.Ok) ratios=$(Format-Ratios $vmCtrl3.Ratios)"
    Start-Sleep -Milliseconds 1000
    try { Save-FullScreenshot (Shot 'task18-05-full-after-ctrl3.png') } catch {}
    try { $null = Dump-UIA 'full-after-ctrl3' } catch {}
    $gateCtrl3 = if ($vmCtrl3.Ok) { 'PASS' } else { 'FAIL' }
    Log-Gate 'ctrl3-dispatch-full' $gateCtrl3 "went Thumbnail via toolbar (best=$($vmThumb.Best)), clicked tile ($tileClicked), Ctrl+3 via keybd_event(0x33): bold-best=$($vmCtrl3.Best) ratios=$(Format-Ratios $vmCtrl3.Ratios) (screenshot task18-05-full-after-ctrl3.png)"
    if (-not $vmCtrl3.Ok) {
        # Fallback so downstream Full legs still run; gate stays FAIL.
        $root = Get-Root
        $null = Invoke-ButtonByName $root $BtnFull
        $vmFb = Wait-ActiveMode 'full' 15
        $note += "ctrl3Fallback toolbarFull best=$($vmFb.Best) ok=$($vmFb.Ok)"
        Start-Sleep -Milliseconds 800
    }

    # ================= Per-item strip rows =================
    # Ensure the second item is rendered (wheel down if needed),
    # then collect geometry fresh.
    $geom = Get-FullGeometry $diskItems $expectedTitles
    if ($null -eq (Find-GeomItem $geom 1)) {
        $note += "rowsGeom second item not rendered initially; wheeling down to reveal"
        $wrNow = Get-WindowRectSafe
        $wheelX = [int](($wrNow.Left + $wrNow.Right) / 2)
        $wheelY = [int](($wrNow.Top + $wrNow.Bottom) / 2)
        for ($wi = 0; $wi -lt 6; $wi++) {
            Mouse-WheelAt $wheelX $wheelY 3
            Start-Sleep -Milliseconds 700
            $geom = Get-FullGeometry $diskItems $expectedTitles
            $note += "rowsGeom wheelTry$wi items=$($geom.Items.Count)"
            if ($null -ne (Find-GeomItem $geom 1)) { break }
        }
    }
    $note += "rowsGeom items=$($geom.Items.Count) bandsAll=$(@($geom.BandsAll).Count) container=$(($geom.Container | ConvertTo-Json -Compress))"
    foreach ($b in @($geom.BandsAll)) {
        $note += "bandAll ct=$($b.Ct) name=[$($b.Name)] rect=$($b.X),$($b.Y) $($b.W)x$($b.H)"
    }
    $rowsGateVals = @{}
    $rowsGateDetails = @{}
    for ($idx = 0; $idx -lt $diskItems.Count; $idx++) {
        $scr = [long]$diskItems[$idx].screens
        $expRows = Expected-Rows $scr
        $expH = Expected-Height $scr
        $gi = Find-GeomItem $geom $idx
        if ($null -eq $gi) {
            $rowsGateVals[$idx] = 'FAIL'
            $rowsGateDetails[$idx] = "item$idx title not found in Full (screens=$scr expectedRows=$expRows expectedHeight=$expH)"
            continue
        }
        $bandCount = @($gi.Bands).Count
        $bandHeights = @($gi.Bands | ForEach-Object { $_.H })
        # Strip divs are absent from the AX tree (run-2 dump), so
        # rows are proven by UIA heights instead (brief: "row count
        # via UIA heights"): (a) heart->title distance ~= rows*140
        # CSS (heart sits at the block top, title text directly
        # under the strips; run-2 constants cancel to ~0), and
        # (b) title-to-title delta ~= this item's block height
        # (rows*140+30). UIA rects are physical px; CSS lengths
        # scale by DpiScale (125% here: 140 CSS = 175 physical).
        $scaleDpi = [double]$script:DpiScale
        $heartTxt = 'no-heart'
        $heartOk = $false
        if ($null -ne $gi.Heart) {
            $distCss = [Math]::Round(([int]$gi.TitleRect.Y - [int]$gi.Heart.Y) / $scaleDpi, 2)
            $heartTxt = "heart=$($gi.Heart.X),$($gi.Heart.Y) $($gi.Heart.W)x$($gi.Heart.H) heartTitleDistCss=$distCss expectedStripsCss=$($expRows * $FULL_IMG_H)"
            $heartOk = ([Math]::Abs($distCss - $expRows * $FULL_IMG_H) -le 12)
        }
        # Title-delta: delta to the NEXT title == this item's
        # expected block height (same in-block text offset).
        $deltaTxt = 'no-next-title'
        $deltaOk = $false
        $orderedItems = @($geom.Items)
        $pos = -1
        for ($k = 0; $k -lt $orderedItems.Count; $k++) { if ([int]$orderedItems[$k].DiskIndex -eq $idx) { $pos = $k; break } }
        if ($pos -ge 0 -and $pos -lt ($orderedItems.Count - 1)) {
            $deltaPhys = [int]$orderedItems[$pos + 1].TitleRect.Y - [int]$gi.TitleRect.Y
            $deltaCss = [Math]::Round($deltaPhys / $scaleDpi, 2)
            $deltaTxt = "titleDeltaPhys=$deltaPhys titleDeltaCss=$deltaCss expectedHeightCss=$expH diffCss=$([Math]::Round([Math]::Abs($deltaCss - $expH),2))"
            $deltaOk = ([Math]::Abs($deltaCss - $expH) -le 12)
        }
        $stripPass = ($bandCount -gt 0) -and ($bandCount -eq $expRows)
        $passRows = $stripPass -or $heartOk -or $deltaOk
        $rowsGateVals[$idx] = if ($passRows) { 'PASS' } else { 'FAIL' }
        $rowsGateDetails[$idx] = "item$idx hash=$($diskItems[$idx].hash) screens=$scr expectedRows=$expRows (ceil(max(screens,1)/$PerRow)) expectedHeightCss=$expH scale=$scaleDpi observedBands=$bandCount bandHeights=[$($bandHeights -join '|')] titleRect=$(($gi.TitleRect | ConvertTo-Json -Compress)) $heartTxt $deltaTxt stripPass=$stripPass heartOk=$heartOk deltaOk=$deltaOk (screenshots task18-05-full-after-ctrl3.png + task18-06-full-scrolled.png)"
    }
    $gateRows0 = if ($rowsGateVals.ContainsKey(0)) { $rowsGateVals[0] } else { 'FAIL' }
    $gateRows1 = if ($rowsGateVals.ContainsKey(1)) { $rowsGateVals[1] } else { 'FAIL' }
    Log-Gate 'full-strip-rows-item0' $gateRows0 $rowsGateDetails[0]
    Log-Gate 'full-strip-rows-item1' $gateRows1 $rowsGateDetails[1]

    # ================= Observation: fixed-width clipping =================
    try {
        # The scroll container div is absent from the AX tree
        # (run-2 dump), so its right edge is estimated from the
        # details pane: paneLeft ~= DetailsHeadingX - (border1 +
        # pad10) CSS, containerRight ~= paneLeft - flex gap12 CSS.
        # Strip left ~= heart0.X (see Get-StripPoint).
        $scaleObs = [double]$script:DpiScale
        $giObs0 = Find-GeomItem $geom 0
        $stripLeftObs = -1; $stripRightObs = -1
        if ($null -ne $giObs0 -and $null -ne $giObs0.Heart) {
            $stripLeftObs = [int]$giObs0.Heart.X
            $stripRightObs = [int]($stripLeftObs + $StripW * $scaleObs)
        }
        $paneLeftObs = -1; $contRightObs = -999
        if ($geom.DetailsHeadX -ge 0) {
            $paneLeftObs = [int]($geom.DetailsHeadX - 11 * $scaleObs)
            $contRightObs = [int]($paneLeftObs - 12 * $scaleObs)
        }
        $clipPx = if ($stripRightObs -ge 0 -and $contRightObs -ge 0) { $stripRightObs - $contRightObs } else { -999 }
        $winWpx = if ($null -ne $geom.Win) { $geom.Win.W } else { -1 }
        $winHpx = if ($null -ne $geom.Win) { $geom.Win.H } else { -1 }
        $cliObs = $geom.Client
        $obsClipWidth = if (($clipPx -le 2) -and ($clipPx -ne -999)) { 'PASS' } else { 'FAIL' }
        Log-Obs 'obs-fixed-width-clipping' $obsClipWidth "window=${winWpx}x${winHpx} client=$(($cliObs | ConvertTo-Json -Compress)) scale=$scaleObs stripLeft=$stripLeftObs stripRight=$stripRightObs (stripLeft+$([Math]::Round($StripW,2))Css*scale) detailsHeadX=$($geom.DetailsHeadX) paneLeftEst=$paneLeftObs containerRightEst=$contRightObs clipPx=$clipPx bandsAll=$(@($geom.BandsAll).Count); PASS=no clipping, FAIL=right thumbs clipped by overflow-x hidden container (cosmetic deviation, spec-recorded fixed gallery width; screenshots task18-04/05 + visual eyeball in report)"
    } catch {
        $obsClipWidth = 'FAIL'
        Log-Obs 'obs-fixed-width-clipping' $obsClipWidth "observation error: $_ (cosmetic only)"
    }

    # ================= Scroll reaches second item =================
    $geomPreScroll = Get-FullGeometry $diskItems $expectedTitles
    $giSecondPre = Find-GeomItem $geomPreScroll 1
    $cliPre = $geomPreScroll.Client
    $secondPreTxt = if ($null -ne $giSecondPre) { "titleRect=$(($giSecondPre.TitleRect | ConvertTo-Json -Compress)) heart=$($giSecondPre.Heart.X),$($giSecondPre.Heart.Y) bands=$(@($giSecondPre.Bands).Count) client=$(($cliPre | ConvertTo-Json -Compress))" } else { 'not-found' }
    $preVisible = ($null -ne $giSecondPre) -and ($null -ne $cliPre) -and ($giSecondPre.TitleRect.Cy -ge ($cliPre.Y + 15)) -and ($giSecondPre.TitleRect.Cy -le ($cliPre.Y + $cliPre.H - 15))
    # Inner container wheel alone cannot bring item1 on screen
    # (max inner scroll = total 900 - viewport 850 CSS, and the
    # page itself is taller than the window), so Ensure also
    # wheels the outer document and tries AX ScrollIntoView.
    $ensScroll = Ensure-FullItemVisible $diskItems $expectedTitles 1 'title'
    $geomPostScroll = Get-FullGeometry $diskItems $expectedTitles
    $giSecondPost = Find-GeomItem $geomPostScroll 1
    $cliPost = $geomPostScroll.Client
    $visibleOk = $false; $secondPostTxt = 'not-found'
    if ($null -ne $giSecondPost -and $null -ne $cliPost) {
        $secondPostTxt = "titleRect=$(($giSecondPost.TitleRect | ConvertTo-Json -Compress)) heart=$($giSecondPost.Heart.X),$($giSecondPost.Heart.Y) bands=$(@($giSecondPost.Bands).Count) client=$(($cliPost | ConvertTo-Json -Compress))"
        $visibleOk = ($giSecondPost.TitleRect.Cy -ge ($cliPost.Y + 15)) -and ($giSecondPost.TitleRect.Cy -le ($cliPost.Y + $cliPost.H - 15))
    }
    try { Save-FullScreenshot (Shot 'task18-06-full-scrolled.png') } catch {}
    $gateScroll = if ($visibleOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'scroll-reaches-second' $gateScroll "beforeVisible=$preVisible before: $secondPreTxt; ensure: [$ensScroll]; after: $secondPostTxt visibleInClient=$visibleOk (screenshot task18-06-full-scrolled.png)"

    # ================= Click selects each item =================
    # Item1 first: the Ctrl+3 leg's tile click already selected
    # item0 in Thumbnail, so selecting item1 is a genuine switch
    # (run 3 false-positive: item0 was pre-selected).
    $sel1 = Select-FullItem $diskItems $expectedTitles 1 'item1'
    $gateSelect1 = if ($null -ne $sel1) { 'PASS' } else { 'FAIL' }
    Log-Gate 'click-selects-item1' $gateSelect1 "plain click on item1 strip0 (x=+180Css from strip left): $sel1 (details pane fileName=$($diskItems[1].fileName))"
    try { Save-FullScreenshot (Shot 'task18-07-selected-item1.png') } catch {}
    $sel0 = Select-FullItem $diskItems $expectedTitles 0 'item0'
    $gateSelect0 = if ($null -ne $sel0) { 'PASS' } else { 'FAIL' }
    Log-Gate 'click-selects-item0' $gateSelect0 "plain click on item0 strip0 (x=+180Css from strip left): $sel0 (details pane fileName=$($diskItems[0].fileName))"
    try { Save-FullScreenshot (Shot 'task18-08-selected-item0.png') } catch {}

    # ================= Observation: title clipping (selected) =================
    try {
        # Selected item at this point is item0 (selects ran 1 -> 0).
        $ensTitle = Ensure-FullItemVisible $diskItems $expectedTitles 0 'title'
        $note += "titleCropEnsure $ensTitle"
        $geomSel = Get-FullGeometry $diskItems $expectedTitles
        $giSel = Find-GeomItem $geomSel 0
        if ($null -eq $giSel) { $giSel = Find-GeomItem $geomSel 1 }
        if ($null -ne $giSel) {
            $cropInfo = Save-TitleCrop (Shot 'task18-08b-title-crop-selected.png') $giSel.TitleRect
            $th = [int]$giSel.TitleRect.H
            # Selected border is 2px => title box 18px (home.rs
            # full_title_height). PASS (preliminary, pixel-based;
            # final eyeball verdict recorded in the report) when the
            # box is >=18px and no dark text pixels touch its bottom
            # 2 rows.
            $dbc = 0
            if ($cropInfo -match 'darkBottom2Rows=(\d+)') { $dbc = [int]$Matches[1] }
            $bottomTouch = ($dbc -gt [Math]::Max(10, [int]($giSel.TitleRect.W * 0.02)))
            $thCss = [Math]::Round($th / [double]$script:DpiScale, 2)
            $obsTitleClip = if (($thCss -ge 16) -and (-not $bottomTouch)) { 'PASS' } else { 'FAIL' }
            Log-Obs 'obs-title-clipping-selected' $obsTitleClip "selected item$($giSel.DiskIndex) titleRect=$(($giSel.TitleRect | ConvertTo-Json -Compress)) titleHphys=$th titleHCss=$thCss scale=$($script:DpiScale) (text-run height; div is 18 CSS at 2px selected border) $cropInfo; crop screenshot task18-08b-title-crop-selected.png for eyeball (cosmetic only; pixel heuristic, final eyeball in report)"
            $note += "titleCrop $cropInfo titleH=$th"
        } else {
            $obsTitleClip = 'FAIL'
            Log-Obs 'obs-title-clipping-selected' $obsTitleClip "no Full title found after selection legs (cosmetic observation unavailable)"
        }
    } catch {
        $obsTitleClip = 'FAIL'
        Log-Obs 'obs-title-clipping-selected' $obsTitleClip "observation error: $_ (cosmetic only)"
    }

    # ================= Ctrl+Shift+click on SECOND strip row =================
    $targetIdx = -1
    for ($i = 0; $i -lt $diskItems.Count; $i++) { if ([long]$diskItems[$i].screens -gt $PerRow) { $targetIdx = $i; break } }
    if ($targetIdx -lt 0) {
        $gateCtrlShift = 'FAIL'
        Log-Gate 'ctrlshift-second-strip-defaultscreen' $gateCtrlShift "no item with screens>per_row($PerRow) in copy .vha2; second-strip-row leg not applicable (screens: $(@($diskItems | ForEach-Object { $_.screens }) -join '|'))"
    } else {
        $targetItem = $diskItems[$targetIdx]
        $targetHash = "$($targetItem.hash)"
        $targetScreens = [long]$targetItem.screens
        # Fresh geometry; reveal the item if needed (page +
        # container scroll until its title is on screen; strip
        # row 1 sits above the title, so it is visible too).
        $ensCs = Ensure-FullItemVisible $diskItems $expectedTitles $targetIdx 'point1'
        $note += "ctrlShiftEnsure $ensCs"
        $geomT = Get-FullGeometry $diskItems $expectedTitles
        $giT = Find-GeomItem $geomT $targetIdx
        if ($null -eq $giT) {
            $gateCtrlShift = 'FAIL'
            Log-Gate 'ctrlshift-second-strip-defaultscreen' $gateCtrlShift "target item$targetIdx (screens=$targetScreens) title/geometry not found in Full; leg could not be aimed"
        } else {
            # Column choice: prefer column 1 (frac 0.375) of strip
            # row 1; fall back to column 0 if that x would land at/
            # beyond the scroll container's right edge.
            $scaleCs = [double]$script:DpiScale
            $contRightT = 999999
            if ($geomT.DetailsHeadX -ge 0) { $contRightT = [int]($geomT.DetailsHeadX - 23 * $scaleCs) }
            $col = 1
            $frac = ($col + 0.5) / $PerRow
            $ptProbe = Get-StripPoint $giT $targetItem 1 $frac
            if ($ptProbe.X -ge ($contRightT - 10)) {
                $col = 0; $frac = ($col + 0.5) / $PerRow
                $ptProbe = Get-StripPoint $giT $targetItem 1 $frac
            }
            $expectedThumb = [int][Math]::Min(1 * $PerRow + $col, $targetScreens - 1)
            $ptT = Get-StripPoint $giT $targetItem 1 $frac
            $beforeDs = Get-DiskDefaultScreen $targetHash
            $note += "ctrlShiftTarget item$targetIdx hash=$targetHash screens=$targetScreens stripRow=1 col=$col frac=$frac click=$($ptT.X),$($ptT.Y) stripLeft=$($ptT.StripLeft) stripTop=$($ptT.StripTop) stripWpx=$($ptT.StripWpx) src=$($ptT.Source) containerRight=$contRightT expectedThumb=$expectedThumb diskBefore present=$($beforeDs.Present) value=$($beforeDs.Raw)"
            $attemptsTxt = @()
            $diskValTxt = 'none'
            $csOk = $false
            for ($csTry = 1; $csTry -le 2 -and -not $csOk; $csTry++) {
                # Re-aim with fresh geometry each try (same column).
                $geomT2 = Get-FullGeometry $diskItems $expectedTitles
                $giT2 = Find-GeomItem $geomT2 $targetIdx
                if ($null -ne $giT2) {
                    $ptT = Get-StripPoint $giT2 $targetItem 1 $frac
                }
                $how = Chord-Mouse-Click $ptT.X $ptT.Y
                $attemptsTxt += "try$csTry $how aim=$($ptT.X),$($ptT.Y) stripLeft=$($ptT.StripLeft) stripTop=$($ptT.StripTop) src=$($ptT.Source)"
                $pollOk = Poll-FileCond 14 { (Get-DiskDefaultScreen $targetHash).Value -eq $expectedThumb }
                $afterDs = Get-DiskDefaultScreen $targetHash
                $diskValTxt = "present=$($afterDs.Present) value=$($afterDs.Raw)"
                $note += "ctrlShiftTry$csTry pollOk=$pollOk disk=$diskValTxt expected=$expectedThumb"
                if ($pollOk) { $csOk = $true; break }
                # Retry only when nothing was set at all (a wrong
                # value is a recorded app result, not a delivery
                # miss; re-clicking could toggle it clear).
                if ($afterDs.Present) { break }
            }
            try { Save-FullScreenshot (Shot 'task18-09-ctrlshift-after.png') } catch {}
            $gateCtrlShift = if ($csOk) { 'PASS' } else { 'FAIL' }
            Log-Gate 'ctrlshift-second-strip-defaultscreen' $gateCtrlShift "Ctrl+Shift+click (keybd held) on strip_row=1 of item$targetIdx (hash=$targetHash screens=$targetScreens perRow=$PerRow): column=$col frac_x=$([Math]::Round($frac,4)) (clickX=stripLeft+$([Math]::Round($frac * $StripW,2))CssPx = $($ptT.X) physical) expectedThumb=$expectedThumb (=1*$PerRow+$col clamped to screens-1); attempts: [$($attemptsTxt -join '; ')]; final disk copy .vha2 defaultScreen $diskValTxt (screenshot task18-09-ctrlshift-after.png)"
        }
    }

    # ================= Dblclick opens item (designated copy) =================
    $dblIdx = 0
    $dblItem = $diskItems[$dblIdx]
    $dblHash = "$($dblItem.hash)"
    $tpBefore = Get-DiskTimesPlayed $dblHash
    $handlesBefore = @((Get-TopLevelWindows) | ForEach-Object { $_.Handle })
    $note += "dblclickTarget item$dblIdx hash=$dblHash file=$($dblItem.fileName) timesPlayedBefore=$tpBefore topWindowsBefore=$($handlesBefore.Count)"
    $ensDbl = Ensure-FullItemVisible $diskItems $expectedTitles $dblIdx 'point0'
    $note += "dblclickEnsure $ensDbl"
    $geomD = Get-FullGeometry $diskItems $expectedTitles
    $giD = Find-GeomItem $geomD $dblIdx
    $dblDetail = ''
    if ($null -eq $giD) {
        $gateDblClick = 'FAIL'
        Log-Gate 'dblclick-opens-item' $gateDblClick "item$dblIdx geometry not found in Full; dblclick could not be aimed (timesPlayedBefore=$tpBefore)"
    } else {
        $ptD = Get-StripPoint $giD $dblItem 0 (180.0 / $StripW)
        $dblX = $ptD.X; $dblY = $ptD.Y
        Mouse-DoubleClick $dblX $dblY
        $dblDetail = "dblclick=$dblX,$dblY stripLeft=$($ptD.StripLeft) stripTop=$($ptD.StripTop) src=$($ptD.Source)"
        # Poll for a launched player window and/or the disk
        # timesPlayed increment.
        $playerSeen = @()
        $tpAfter = $tpBefore
        $deadlineD = (Get-Date).AddSeconds(16)
        while ((Get-Date) -lt $deadlineD) {
            $news = @()
            foreach ($w in (Get-TopLevelWindows)) {
                if ($handlesBefore -notcontains $w.Handle -and $w.Handle -ne $script:Hwnd) { $news += $w }
            }
            if ($news.Count -ge 1 -and $playerSeen.Count -eq 0) { $playerSeen = @($news) }
            $tpAfter = Get-DiskTimesPlayed $dblHash
            if ($playerSeen.Count -ge 1 -and $tpAfter -gt $tpBefore) { break }
            if ($tpAfter -gt $tpBefore -and $playerSeen.Count -ge 1) { break }
            Start-Sleep -Milliseconds 500
        }
        # One settling poll if the player appeared but the disk
        # write lagged (open path saves before launch, so this is
        # normally already true).
        if ($tpAfter -le $tpBefore) {
            $null = Poll-FileCond 10 { (Get-DiskTimesPlayed $dblHash) -gt $tpBefore }
            $tpAfter = Get-DiskTimesPlayed $dblHash
        }
        try { Save-FullScreenshot (Shot 'task18-10-dblclick-open.png') } catch {}
        $closeDetail = Close-NewPlayerWindows $handlesBefore
        try { [void][Win32T18]::SetForegroundWindow($script:Hwnd) } catch {}
        Start-Sleep -Milliseconds 600
        $tpFinal = Get-DiskTimesPlayed $dblHash
        $errHit = Test-TextPresent (Get-Root) (JP @(0x30A8,0x30E9,0x30FC))
        $incOk = ($tpFinal -gt $tpBefore)
        $gateDblClick = if ($incOk -or $playerSeen.Count -ge 1) { 'PASS' } else { 'FAIL' }
        $playerTxt = if ($playerSeen.Count -ge 1) { (@($playerSeen) | ForEach-Object { "handle=$($_.Handle) pid=$($_.Pid) name=[$($_.Name)] class=[$($_.ClassName)]" }) -join '; ' } else { 'none' }
        Log-Gate 'dblclick-opens-item' $gateDblClick "dblclick on item$dblIdx strip0 at designated COPY: $dblDetail; timesPlayed disk $tpBefore->$tpFinal incremented=$incOk; playerWindowSeen=$($playerSeen.Count) [$playerTxt]; playerClose: $closeDetail; appErrorDialogTextAfter=[$errHit] (screenshot task18-10-dblclick-open.png)"
    }

    # ================= Back to Thumbnail (regression) =================
    $root = Get-Root
    $thumbOkInvoked = Invoke-ButtonByName $root $BtnThumb
    # Page may be scrolled down from the Full legs; wheel the
    # outer document back up so the toolbar is on screen for the
    # bold-ratio sampling.
    try {
        $wrB2 = Get-WindowRectSafe
        Mouse-WheelAt ([int]($wrB2.Right - 260)) ([int]($wrB2.Top + 300)) (-6)
    } catch {}
    Start-Sleep -Milliseconds 600
    $vmBack = Wait-ActiveMode 'thumb' 15
    $gridBack = $null
    for ($i = 0; $i -lt 40 -and $null -eq $gridBack; $i++) {
        try { $gridBack = Test-TextPresent (Get-Root) $NeedleGrid2 } catch {}
        if ($null -eq $gridBack) { Start-Sleep -Milliseconds 500 }
    }
    $totalBack = Get-GridTotalNow
    $tileImgCount = 0; $tileTitlesBack = @()
    try {
        $rootB = Get-Root
        $wrB = $rootB.Current.BoundingRectangle
        foreach ($img in (Get-ElementsByType $rootB 'ControlType.Image')) {
            try {
                $r = $img.Current.BoundingRectangle
                $cx = $r.X + $r.Width / 2; $cy = $r.Y + $r.Height / 2
                if ($r.Width -ge 100 -and $r.Height -ge 60 -and $cy -gt ($wrB.Y + 150) -and $cx -lt ($wrB.X + $wrB.Width * 0.75)) { $tileImgCount += 1 }
            } catch {}
        }
        foreach ($exp in $expectedTitles) {
            $hit = $null
            foreach ($el in (Get-AllElements $rootB)) {
                try {
                    if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
                    $r = $el.Current.BoundingRectangle
                    $cx = $r.X + $r.Width / 2; $cy = $r.Y + $r.Height / 2
                    if ($cy -le ($wrB.Y + 150) -or $cx -ge ($wrB.X + $wrB.Width * 0.75)) { continue }
                    if (Title-Matches "$($el.Current.Name)" "$($exp.Title)") { $hit = "$($el.Current.Name)"; break }
                } catch {}
            }
            $tileTitlesBack += "item$($exp.DiskIndex)=[$hit]"
        }
    } catch { $note += "thumbBackObserveErr: $_" }
    try { Save-FullScreenshot (Shot 'task18-11-thumbnail-back.png') } catch {}
    $titlesBackOk = ($tileTitlesBack -join '|') -notmatch '=\[\]'
    $gateThumbBack = if ($vmBack.Ok -and ($null -ne $gridBack) -and ($totalBack -eq 2) -and ($tileImgCount -ge 2) -and $titlesBackOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'thumbnail-regression' $gateThumbBack "toolbar Thumbnail invoked=$thumbOkInvoked bold-best=$($vmBack.Best) calibrated=$($vmBack.Calibrated) scoreThumb=$($vmBack.ScoreThumb) scoreFull=$($vmBack.ScoreFull) ratios=$(Format-Ratios $vmBack.Ratios) grid=[$gridBack] total=$totalBack tileImages=$tileImgCount tileTitles=[$($tileTitlesBack -join '|')] (screenshot task18-11-thumbnail-back.png)"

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
    $note += "afterCloseDiskImages=$(if ($null -ne $hubFinal) { @($hubFinal.images).Count } else { 'unreadable' }) [$($finalDesc -join '; ')]"
    Log-Step 'clean-close' 'PASS' "clean X exit after all legs"

    $coreGates = @($gateInputDirs, $gateScreens, $gateFullToolbar, $gateCtrl3, $gateRows0, $gateRows1, $gateScroll, $gateSelect0, $gateSelect1, $gateCtrlShift, $gateDblClick, $gateThumbBack)
    $corePass = ($coreGates -notcontains 'FAIL') -and ($coreGates -notcontains 'FAIL-DEAD')
    $pass = $corePass
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task18-99-failure.png') }
    } catch {}
    try { $null = Dump-UIA 'failure' } catch {}
    $note += "EXCEPTION: $_"
    Log-Step 'journey-exception' 'FAIL' "$_"
    $pass = $false
    $corePass = $false
} finally {
    $env:PORTABLE_EXECUTABLE_DIR = $prevPortable
    # Last-resort player-window cleanup (handles recorded at launch).
    try {
        foreach ($h in @($script:PlayerHandles)) {
            if ($h -ne 0) { [void][Win32T18]::PostMessage([IntPtr]$h, 0x0010, 0, [IntPtr]::Zero) }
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
    journey = 'task18-full-view'
    pass = $pass
    corePass = $corePass
    gates = ($gateResults -join '; ')
    obsFixedWidthClipping = $obsClipWidth
    obsTitleClippingSelected = $obsTitleClip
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
Write-Output "SUMMARY pass=$pass corePass=$corePass guardOk=$guardOk spikeFinalOk=$spikeFinalOk obsClipWidth=$obsClipWidth obsTitleClip=$obsTitleClip"
Write-Output "GATES:"
foreach ($g in $gateResults) { Write-Output "  $g" }
if ($pass) { exit 0 } else { exit 1 }
