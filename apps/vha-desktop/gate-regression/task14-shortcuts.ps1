# Task 14 (Phase 3 slice 6): GUI verification of global keyboard
# shortcuts + the Settings shortcuts editor on throwaway fixture
# COPIES.
#
# Setup: TWO fixture hub copies (guarded hub .vha2 + assets copied;
# ONLY the copies' inputDirs rewritten to exactly the designated
# dioxus-spike-videos dir, asserted pre-launch). The app runs
# against a fresh temp portable settings COPY via
# PORTABLE_EXECUTABLE_DIR for every launch (single launch here;
# hub2 is opened mid-journey for probe P6). The guarded originals
# (Downloads\visual-check2 when present, else the %TEMP% copy; the
# path used is logged) must keep their SHA-256 before/after.
#
# Core journey (brief): open hub copy -> Ctrl+2 (Filmstrip) ->
# Ctrl+1 (Thumbnails) -> Ctrl+D (dark flips; settings COPY
# buttonSettings.darkMode.toggled persisted) -> Ctrl+O (Settings
# opens) -> Ctrl+O again (returns) -> type query -> Ctrl+0 (query
# cleared) -> editor: click darkMode chip, press `e` (settings COPY
# shortcuts has e->darkMode and no d entry, persisted immediately)
# -> Ctrl+E fires (dark flips), Ctrl+D inert -> rebind attempt `q`
# rejected (unchanged) -> click darkMode chip, press `e` (same-key)
# => binding removed -> Ctrl+W LAST (clean exit; settings COPY on
# disk contains the full shortcuts object).
#
# Mandatory probe legs (Task 2/3 reviews; recorded PASS/FAIL with
# evidence, app code NOT fixed here):
#   P1 focus retention: search focused -> Ctrl+O -> WITHOUT
#      clicking Ctrl+D and Ctrl+O again: does the chord dispatch?
#   P2 prevent_default: Ctrl+0 and Ctrl+1..7 fire without webview
#      zoom side effects (element-rect scale compared).
#   P3 capture leak: arm toggleSettings chip, Ctrl+D must bind
#      (d->toggleSettings on disk) WITHOUT toggling dark mode.
#   P4 editor Space/Enter/Esc: arm darkMode chip, press Space
#      (then Enter, then Esc control leg): capture must end and
#      NOT re-arm (chip highlight pixel + functional letter
#      discriminator).
#   P5 focus-escape: arm darkMode chip, click the non-focusable
#      section heading, press `e`: recorded whether the capture
#      handler still sees it.
#   P6 hub-open query parity (informational): query set, open the
#      second fixture hub via the header path; record whether the
#      query persists.
# Probes are non-fatal to the core pass except where a probe leg
# IS a core leg (P1's Ctrl+O close, P2's Ctrl+0); fallbacks used
# to continue the journey are logged. Evidence -> task14-out/.
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnBackHome = JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)
$BtnThumb    = JP @(0x30B5,0x30E0,0x30CD,0x30A4,0x30EB)
$BtnFilm     = JP @(0x30D5,0x30A3,0x30EB,0x30E0,0x30B9,0x30C8,0x30EA,0x30C3,0x30D7)
$BtnClips    = JP @(0x30AF,0x30EA,0x30C3,0x30D7)
$TxtShortcutHeading = JP @(0x30AD,0x30FC,0x30DC,0x30FC,0x30C9,0x30B7,0x30E7,0x30FC,0x30C8,0x30AB,0x30C3,0x30C8)
$NeedleGrid1 = 'rendering 0..1 of 1'
$NeedleGrid0 = 'rendering 0..0 of 0'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$ExactInput  = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$QueryText   = 'zzzqqq'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task14-out'
$Copy1Dir = Join-Path $env:TEMP 'opencode\dioxus-task14-copy1'
$Copy2Dir = Join-Path $env:TEMP 'opencode\dioxus-task14-copy2'
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task14-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task14-shortcuts-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
# Env-gated dispatcher trace (fix wave P2 evidence): the app
# appends one decision line per root keydown to this file when
# VHA_KEY_TRACE is set; inherited by the launched process.
$KeyTracePath = Join-Path $OutDir 'key-trace.log'
if (Test-Path $KeyTracePath) { Remove-Item $KeyTracePath -Force }
$env:VHA_KEY_TRACE = $KeyTracePath
if ($ExactInput -match 'aniota') { throw "source dir must never be aniota: $ExactInput" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT14 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T14 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT14 rect);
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
    $r = New-Object RECT14
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T14]::GetWindowRect($script:Hwnd, [ref]$r) }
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
function Find-ButtonsExact($root, [string]$name) {
    $out = @()
    foreach ($b in (Get-Buttons $root)) {
        try { if ($b.Current.Name -eq $name) { $out += $b } } catch {}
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
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = [int]$r.Width; H = [int]$r.Height }
}
function Ensure-Foreground {
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([Win32T14]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T14]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T14]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T14]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T14]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-WheelDown([int]$notches) {
    # dwData carry the signed wheel delta in the high word.
    Ensure-Foreground
    $wr = Get-WindowRectSafe
    Mouse-Move ([int](($wr.Left + $wr.Right) / 2)) ([int](($wr.Top + $wr.Bottom) / 2))
    for ($i = 0; $i -lt $notches; $i++) {
        $delta = [uint32]([uint16](-120))
        [Win32T14]::mouse_event(0x0800, 0, 0, $delta * 65536, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 120
    }
    Start-Sleep -Milliseconds 400
}
function Key-Down([byte]$vk) { [Win32T14]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T14]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Key-Press([byte]$vk) {
    Ensure-Foreground
    Key-Down $vk
    Start-Sleep -Milliseconds 130
    Key-Up $vk
    Start-Sleep -Milliseconds 120
}
function Chord-Press([byte]$vk) {
    # Ctrl+<vk> via keybd_event (task11 modifier precedent).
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
function Vk-ForChar([string]$ch) {
    return [byte][char]::ToUpperInvariant($ch[0])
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
function Get-FocusedElementName {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try { if ($el.Current.HasKeyboardFocus) { return "$($el.Current.ControlType.ProgrammaticName) name=[$($el.Current.Name)]" } } catch {}
    }
    return "none"
}
function Test-FolderDialogOpen {
    $dlgTitle = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x30FC,0x306E,0x9078,0x629E)
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $dlgTitle)
    $dlg = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    return ($null -ne $dlg)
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
    $r = New-Object RECT14
    [void][Win32T14]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T14]::SetForegroundWindow($h)
    $ready = $false
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            $root = Get-Root
            $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
            $ready = ($names -contains $BtnHome) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings) -and ($names -contains $BtnPersons)
        } catch {}
    }
    if (-not $ready) { throw "header buttons not ready" }
    $visibleAtMax = [Win32T14]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T14]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T14]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
    }
    $wr = Get-WindowRectSafe
    $script:note += "launchMaximize visibleBefore=$visibleAtMax rect=$($wr.Left),$($wr.Top)-$($wr.Right),$($wr.Bottom)"
    return @{ Proc = $p; Hwnd = $h }
}
function Open-HubViaDialog($proc, [string]$path) {
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub button not invoked" }
    Start-Sleep -Milliseconds 1800
    $dlgs = @(Get-DialogWindows $proc.Id)
    if ($dlgs.Count -ge 1) {
        try { [void][Win32T14]::SetForegroundWindow([IntPtr]$dlgs[0].Current.NativeWindowHandle) } catch {}
    }
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait($path)
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 600
    return $dlgs.Count
}
function Wait-Exited($proc, [int]$seconds) {
    for ($i = 0; $i -lt ($seconds * 4); $i++) {
        $proc.Refresh()
        if ($proc.HasExited) { return $true }
        Start-Sleep -Milliseconds 250
    }
    $proc.Refresh(); return $proc.HasExited
}
function Return-Home-FromSettings([string]$gridNeedle) {
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnPersons)) { throw "Persons nav not invoked (return home)" }
    $back = Wait-Button (Get-Root) $BtnBackHome 15
    if (-not $back) { throw "Back to Home button not shown on Persons screen" }
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnBackHome)) { throw "Back to Home not invoked" }
    $g = Wait-Text (Get-Root) $gridNeedle 20
    if ($null -eq $g) { throw "grid [$gridNeedle] not back after returning Home" }
    return $g
}
# ---- disk helpers (always re-read the settings COPY from disk) ----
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
        Start-Sleep -Milliseconds 500
    }
    return $false
}
function Get-DarkToggle {
    try {
        $j = Get-Content $TestSettings -Raw | ConvertFrom-Json
        if ($null -eq $j.buttonSettings) { return $null }
        $prop = $j.buttonSettings.PSObject.Properties['darkMode']
        if ($null -eq $prop -or $null -eq $prop.Value.toggled) { return $null }
        return [bool]$prop.Value.toggled
    } catch { return $null }
}
function Get-ShortcutActionForKey([string]$key) {
    try {
        $j = Get-Content $TestSettings -Raw | ConvertFrom-Json
        if ($null -eq $j.shortcuts) { return $null }
        $prop = $j.shortcuts.PSObject.Properties[$key]
        if ($null -eq $prop) { return $null }
        return "$($prop.Value)"
    } catch { return $null }
}
function Get-ShortcutKeysForAction([string]$action) {
    $keys = @()
    try {
        $j = Get-Content $TestSettings -Raw | ConvertFrom-Json
        if ($null -eq $j.shortcuts) { return $keys }
        foreach ($p in $j.shortcuts.PSObject.Properties) {
            if ("$($p.Value)" -eq $action) { $keys += $p.Name }
        }
    } catch {}
    return $keys
}
function Get-ShortcutsCount {
    try {
        $j = Get-Content $TestSettings -Raw | ConvertFrom-Json
        if ($null -eq $j.shortcuts) { return -1 }
        return @($j.shortcuts.PSObject.Properties).Count
    } catch { return -2 }
}
function Describe-Shortcuts {
    try {
        $j = Get-Content $TestSettings -Raw | ConvertFrom-Json
        if ($null -eq $j.shortcuts) { return "shortcuts=<absent>" }
        $parts = @()
        foreach ($p in $j.shortcuts.PSObject.Properties) { $parts += "$($p.Name)->$($p.Value)" }
        return "shortcutsCount=$($parts.Count) [$($parts -join ';')]"
    } catch { return "shortcuts=<unreadable:$_>" }
}
# ---- fixture copy preparation (task11 precedent) ----
function Prepare-Copy([string]$label, [string]$copyDir) {
    if (Test-Path $copyDir) { Remove-Item $copyDir -Recurse -Force }
    New-Item -ItemType Directory -Path $copyDir | Out-Null
    $hubFileName = Split-Path $VcHub -Leaf
    Copy-Item $VcHub (Join-Path $copyDir $hubFileName)
    $srcHub = Get-Content $VcHub -Raw | ConvertFrom-Json
    $assetDir = "vha-" + $srcHub.hubName
    Copy-Item (Join-Path $VcDir $assetDir) (Join-Path $copyDir $assetDir) -Recurse
    $destHub = Join-Path $copyDir $hubFileName
    $h = Get-Content $destHub -Raw | ConvertFrom-Json
    $h.inputDirs = [pscustomobject]@{ '0' = [pscustomobject]@{ path = $ExactInput; watch = $false } }
    $hubText = $h | ConvertTo-Json -Depth 100
    [System.IO.File]::WriteAllText($destHub, $hubText, (New-Object System.Text.UTF8Encoding($false)))
    $re = (Get-Content $destHub -Raw | ConvertFrom-Json)
    $dirs = @($re.inputDirs.PSObject.Properties)
    if ($dirs.Count -ne 1) { throw "copy$label inputDirs count != 1: $($dirs.Count)" }
    $p0 = "$($dirs[0].Value.path)"
    if ($p0 -ne $ExactInput) { throw "copy$label inputDirs[0] != exact designated string: [$p0] expected [$ExactInput]" }
    if ($p0 -match 'aniota') { throw "copy$label inputDirs references aniota (forbidden)" }
    $script:note += "preparedCopy$label=$copyDir hub=$destHub inputDirs=$p0"
    return $destHub
}
# ---- search input helpers ----
function Find-SearchEdit {
    # The Home search input is the topmost wide Edit in the toolbar
    # (tag-filter edits sit below it when visible). Log candidates.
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
    try { return "$($e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value)" } catch { return $null }
}
function Focus-SearchEdit {
    $e = Find-SearchEdit
    if ($null -eq $e) { throw "search edit not found" }
    Ensure-Foreground
    try { $e.SetFocus() } catch { throw "search SetFocus failed: $_" }
    Start-Sleep -Milliseconds 400
    $f = $false
    try { $f = $e.Current.HasKeyboardFocus } catch {}
    if (-not $f) {
        $null = Scroll-IntoView $e
        Start-Sleep -Milliseconds 400
        $e = Find-SearchEdit
        try { $e.SetFocus() } catch {}
        Start-Sleep -Milliseconds 400
        try { $f = $e.Current.HasKeyboardFocus } catch {}
    }
    return "focused=$f"
}
function Type-IntoSearch([string]$text) {
    $how = Focus-SearchEdit
    [System.Windows.Forms.SendKeys]::SendWait('^a')
    Start-Sleep -Milliseconds 200
    foreach ($ch in $text.ToCharArray()) {
        [System.Windows.Forms.SendKeys]::SendWait([string]$ch)
        Start-Sleep -Milliseconds 80
    }
    Start-Sleep -Milliseconds 500
    $val = Get-SearchValue
    if ($val -ne $text) {
        [System.Windows.Forms.SendKeys]::SendWait('^a')
        Start-Sleep -Milliseconds 200
        foreach ($ch in $text.ToCharArray()) {
            [System.Windows.Forms.SendKeys]::SendWait([string]$ch)
            Start-Sleep -Milliseconds 80
        }
        Start-Sleep -Milliseconds 500
        $val = Get-SearchValue
        $how += "+retyped(val=[$val])"
    } else {
        $how += "+verified(val=[$val])"
    }
    return $how
}
function Click-SearchEdit {
    $e = Find-SearchEdit
    if ($null -eq $e) { throw "search edit not found for click" }
    $ci = Click-ElementCenter $e
    Start-Sleep -Milliseconds 400
    return "mouseclick($ci) focused=$(Get-FocusedElementName)"
}
# ---- view-mode detection ----
function Get-TileImageWidths {
    $widths = @()
    foreach ($img in @(Get-ElementsByType (Get-Root) 'ControlType.Image')) {
        try {
            $r = $img.Current.BoundingRectangle
            if ($r.Width -ge 100 -and $r.Height -ge 60) { $widths += [int]$r.Width }
        } catch {}
    }
    return $widths
}
function Get-BoldRatios {
    # The active view-mode button is bold. One fresh screenshot;
    # per-button ratio of pixels far from the button's dominant
    # (mode) colour. Run 1 sampled the corner pixel, which landed
    # on the border and inverted the thumb ratio (0.99) -- the
    # mode colour is robust against that.
    $tmp = Join-Path $OutDir ("bold-" + [guid]::NewGuid().ToString('N') + ".png")
    Save-FullScreenshot $tmp
    $bmp = [System.Drawing.Bitmap]::FromFile($tmp)
    $result = @{}
    try {
        foreach ($pair in @(@('thumb', $BtnThumb), @('film', $BtnFilm), @('clips', $BtnClips))) {
            $btns = @(Find-ButtonsByName (Get-Root) $pair[1])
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
function Get-ActiveViewMode {
    $b = Get-BoldRatios
    $widths = @(Get-TileImageWidths)
    $maxW = if ($widths.Count -ge 1) { ($widths | Measure-Object -Maximum).Maximum } else { 0 }
    $best = 'unknown'
    $bestVal = -1.0
    foreach ($k in @('thumb', 'film', 'clips')) {
        if ($b.ContainsKey($k) -and $b[$k] -gt $bestVal) { $bestVal = $b[$k]; $best = $k }
    }
    return @{ Bold = $best; Ratios = $b; MaxTileW = [int]$maxW; Widths = $widths }
}
# ---- editor helpers ----
function Find-Chip([string]$action) {
    $btns = @(Find-ButtonsExact (Get-Root) ("shortcut " + $action))
    if ($btns.Count -ge 1) { return $btns[0] }
    return $null
}
function Test-EditorPresent {
    return ($null -ne (Find-Chip 'darkMode'))
}
function Wait-Editor([int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { if (Test-EditorPresent) { return $true } } catch {}
        Start-Sleep -Milliseconds 400
    }
    return $false
}
function Element-InsideWindow($el) {
    $wr = Get-WindowRectSafe
    try {
        $c = Element-Center $el
        return ($c.X -ge $wr.Left -and $c.X -le $wr.Right -and $c.Y -ge $wr.Top -and $c.Y -le $wr.Bottom)
    } catch { return $false }
}
function Scroll-ChipVisible([string]$action) {
    $detail = ''
    for ($attempt = 0; $attempt -lt 6; $attempt++) {
        $chip = Find-Chip $action
        if ($null -eq $chip) { $detail = "chip-notfound"; Start-Sleep -Milliseconds 500; continue }
        if (Element-InsideWindow $chip) { return "visible attempt$attempt $detail" }
        $sc = Scroll-IntoView $chip
        $detail = "scroll($sc)"
        Start-Sleep -Milliseconds 500
        $chip2 = Find-Chip $action
        if ($null -ne $chip2 -and (Element-InsideWindow $chip2)) { return "visibleAfterScroll attempt$attempt $detail" }
        Mouse-WheelDown 6
        $detail += "+wheel"
    }
    $chipF = Find-Chip $action
    if ($null -ne $chipF -and (Element-InsideWindow $chipF)) { return "visibleLate $detail" }
    return "NOTVISIBLE $detail"
}
function Click-Chip([string]$action) {
    $vis = Scroll-ChipVisible $action
    $chip = Find-Chip $action
    if ($null -eq $chip) { throw "chip shortcut $action not found (vis=$vis)" }
    $ci = Click-ElementCenter $chip
    Start-Sleep -Milliseconds 700
    return "action=$action vis=$vis $ci focused=$(Get-FocusedElementName)"
}
function Get-ChipBlueScore([string]$action) {
    # Capturing chip style is solid #005a9c (B-R ~156 at background
    # pixels); a normal chip is ~neutral. Sample a grid of pixels
    # inset from the chip rect in one fresh screenshot. Polls a
    # few seconds for the element (run 1 P5 saw transient -999
    # right after the heading click); -2 = chip offscreen, -1 =
    # never found.
    $chip = $null
    for ($try = 0; $try -lt 8 -and $null -eq $chip; $try++) {
        $chip = Find-Chip $action
        if ($null -eq $chip) { Start-Sleep -Milliseconds 400 }
    }
    if ($null -eq $chip) { return -1 }
    if (-not (Element-InsideWindow $chip)) { return -2 }
    $r = $chip.Current.BoundingRectangle
    $tmp = Join-Path $OutDir ("chip-" + [guid]::NewGuid().ToString('N') + ".png")
    Save-FullScreenshot $tmp
    $bmp = [System.Drawing.Bitmap]::FromFile($tmp)
    $best = -999
    try {
        $xs = @()
        for ($i = 0; $i -le 4; $i++) { $xs += [int]($r.X + 3 + ($r.Width - 6) * $i / 4) }
        $ys = @()
        for ($i = 0; $i -le 2; $i++) { $ys += [int]($r.Y + 3 + ($r.Height - 6) * $i / 2) }
        foreach ($x in $xs) {
            foreach ($y in $ys) {
                if ($x -lt 0 -or $y -lt 0 -or $x -ge $bmp.Width -or $y -ge $bmp.Height) { continue }
                $p = $bmp.GetPixel($x, $y)
                $score = [int]$p.B - [int]$p.R
                if ($score -gt $best) { $best = $score }
            }
        }
    } finally {
        $bmp.Dispose()
        Remove-Item $tmp -Force -ErrorAction SilentlyContinue
    }
    return $best
}
function Ensure-Binding([string]$action, [string]$desiredKey, [string]$label) {
    # Idempotent restore: only press when disk does not already
    # show exactly the desired single binding (avoids same-key
    # removal accidents during probe cleanup).
    $now = @(Get-ShortcutKeysForAction $action)
    if ($now.Count -eq 1 -and $now[0] -eq $desiredKey) {
        return "${label}: already $desiredKey (no press)"
    }
    $before = ($now -join ',')
    for ($try = 1; $try -le 2; $try++) {
        try {
            $null = Click-Chip $action
            Key-Press (Vk-ForChar $desiredKey)
        } catch {
            $script:note += "ensureBinding $action try$try err: $_"
        }
        $ok = Poll-FileCond 10 {
            $ks = @(Get-ShortcutKeysForAction $action)
            ($ks.Count -eq 1 -and $ks[0] -eq $desiredKey)
        }
        if ($ok) { return "${label}: bound $action->$desiredKey try$try (was [$before])" }
        $now = @(Get-ShortcutKeysForAction $action)
        $before = ($now -join ',')
    }
    return "${label}: ENSURE-FAILED $action->${desiredKey} now=[$(@(Get-ShortcutKeysForAction $action) -join ',')]"
}
function Ensure-Dark([bool]$desired, [string]$label) {
    # Requires d->darkMode currently bound on disk (callers ensure).
    $cur = Get-DarkToggle
    if ($cur -eq $desired) { return "${label}: dark already $desired (no chord)" }
    Chord-Press (Vk-ForChar 'd')
    $ok = Poll-FileCond 10 { (Get-DarkToggle) -eq $desired }
    return "${label}: darkEnsure desired=$desired ok=$ok now=$(Get-DarkToggle)"
}
function Ensure-SettingsScreen([string]$label) {
    if (Test-EditorPresent) { return "${label}: already-settings" }
    # Focus inside root then Ctrl+O.
    try { $null = Focus-SearchEdit } catch {}
    Chord-Press (Vk-ForChar 'o')
    if (Wait-Editor 12) { return "${label}: via-ctrl-o" }
    $root = Get-Root
    if (Invoke-ButtonByName $root $BtnSettings) {
        if (Wait-Editor 12) { return "${label}: via-settings-button-fallback" }
    }
    return "${label}: SETTINGS-NOT-REACHED"
}
function Disarm-Capture([string]$action, [string]$label) {
    # Click the chip (focus+arm) then Esc: the root dispatcher's
    # capture branch clears capture on Esc without committing.
    try {
        $null = Click-Chip $action
        Key-Press 0x1B
        Start-Sleep -Milliseconds 600
        $score = Get-ChipBlueScore $action
        $stillArmed = if ($score -gt 60) { ' STILL-ARMED-AFTER-ESC' } else { ' disarmed' }
        return "${label}: disarmViaClickEsc blueScore=$score$stillArmed focused=$(Get-FocusedElementName)"
    } catch {
        return "${label}: disarm-err: $_"
    }
}

$pass = $false
$corePass = $false
$guardOk = $false
$vcSettingsShaBefore = $null
$gateView = 'FAIL-DEAD'
$gateDark = 'FAIL-DEAD'
$gateSettingsToggle = 'FAIL-DEAD'
$gateQueryClear = 'FAIL-DEAD'
$gateRebind = 'FAIL-DEAD'
$gateCtrlE = 'FAIL-DEAD'
$gateCtrlDInert = 'FAIL-DEAD'
$gateQReject = 'FAIL-DEAD'
$gateSameKeyRemove = 'FAIL-DEAD'
$gateCtrlW = 'FAIL-DEAD'
$probeP1 = 'FAIL-DEAD'
$probeP2 = 'FAIL-DEAD'
$probeP3 = 'FAIL-DEAD'
$probeP4Space = 'FAIL-DEAD'
$probeP4Enter = 'FAIL-DEAD'
$probeP4Esc = 'FAIL-DEAD'
$probeP5 = 'FAIL-DEAD'
$probeP6 = 'INFO-DEAD'
$proc = $null
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe (rebuild first)" }
    foreach ($f in @($VcHub, $VcSettings, $ExactInput)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }
    $freeGB = [Math]::Round((Get-PSDrive C).Free / 1GB, 1)
    $note += "diskFreeGB=$freeGB vcHubPathUsed=$VcHub downloadsHubExists=$(Test-Path $DownloadsVcHub)"
    if ($freeGB -lt 20) { throw "disk free too low: $freeGB GB" }
    $srcFiles = @(Get-ChildItem $ExactInput -File)
    $note += "srcDir=$ExactInput srcFiles=$($srcFiles.Count) names=$(($srcFiles | ForEach-Object { $_.Name }) -join '|')"
    if (@($srcFiles | Where-Object { $_.Extension -eq '.mp4' }).Count -ne 2) { throw "source folder does not hold exactly 2 mp4s" }

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF...04B value BEFORE journey" }

    # Fresh portable settings COPY (app never touches the original).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash) $(Describe-Shortcuts) dark=$(Get-DarkToggle)"

    $hub1 = Prepare-Copy '1' $Copy1Dir
    $hub2 = Prepare-Copy '2' $Copy2Dir
    $note += "hub1=$hub1 hub2=$hub2"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch: open fixture copy 1 =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task14-00-launch.png')

    $dlgCount = Open-HubViaDialog $proc $hub1
    $grid = Wait-Text (Get-Root) $NeedleGrid1 25
    $note += "openCopy1 dialogs=$dlgCount grid=[$grid] focused=$(Get-FocusedElementName)"
    if ($null -eq $grid) { throw "grid 'rendering 0..1 of 1' not found after opening copy1" }
    [void][Win32T14]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 1200
    Save-FullScreenshot (Shot 'task14-01-copy1-grid.png')
    Log-Step 'open-copy1' 'PASS' "grid=[$grid] dialogs=$dlgCount"

    # ================= View switches Ctrl+2/Ctrl+1 + P2 (Ctrl+1..7) =================
    # Run 1 drove chords after a UIA SetFocus on the thumbnail
    # button (UIA reports only the webview Pane as focused) and
    # Ctrl+2/Ctrl+7 appeared not to switch while letter chords
    # worked. To separate an injection artifact from a genuine
    # webview-accelerator swallow, this leg uses REAL mouse-click
    # focus (search input first) and, only if the keybd chord does
    # not switch, retries via SendKeys and via a mouse-clicked
    # button focus. Every attempt is logged with its detection.
    $searchRectBefore = $null
    $se0 = Find-SearchEdit
    if ($null -ne $se0) { $r0 = $se0.Current.BoundingRectangle; $searchRectBefore = [int]$r0.Width }
    $note += "searchEditWidthBeforeP2=$searchRectBefore"
    $vmInit = Get-ActiveViewMode
    $note += "viewInit bold=$($vmInit.Bold) ratios=$($vmInit.Ratios | ConvertTo-Json -Compress) maxTileW=$($vmInit.MaxTileW)"

    $filmOk = $false
    $vmFilm = $null
    $filmAttempts = @()
    # Attempt 1: mouse-click search (real DOM focus), keybd Ctrl+2.
    $null = Click-SearchEdit
    Chord-Press (Vk-ForChar '2')
    Start-Sleep -Milliseconds 1200
    $vmFilm = Get-ActiveViewMode
    $filmAttempts += "a1-searchclick-keybd: bold=$($vmFilm.Bold) maxTileW=$($vmFilm.MaxTileW)"
    if ($vmFilm.Bold -eq 'film') { $filmOk = $true }
    if (-not $filmOk) {
        try { Save-FullScreenshot (Shot 'task14-02a-ctrl2-attempt1-failed.png') } catch {}
        # Attempt 2: SendKeys chord from the same search focus.
        Ensure-Foreground
        [System.Windows.Forms.SendKeys]::SendWait('^2')
        Start-Sleep -Milliseconds 1200
        $vmFilm = Get-ActiveViewMode
        $filmAttempts += "a2-searchclick-sendkeys: bold=$($vmFilm.Bold) maxTileW=$($vmFilm.MaxTileW)"
        if ($vmFilm.Bold -eq 'film') { $filmOk = $true }
    }
    if (-not $filmOk) {
        # Attempt 3: mouse-click the thumbnail button, keybd Ctrl+2.
        $thumbBtnEls = @(Find-ButtonsByName (Get-Root) $BtnThumb)
        if ($thumbBtnEls.Count -ge 1) {
            $null = Click-ElementCenter $thumbBtnEls[0]
            Start-Sleep -Milliseconds 600
        }
        Chord-Press (Vk-ForChar '2')
        Start-Sleep -Milliseconds 1200
        $vmFilm = Get-ActiveViewMode
        $filmAttempts += "a3-thumbbtnclick-keybd: bold=$($vmFilm.Bold) maxTileW=$($vmFilm.MaxTileW)"
        if ($vmFilm.Bold -eq 'film') { $filmOk = $true }
    }
    $note += "ctrl2Attempts $($filmAttempts -join '; ') filmOk=$filmOk ratios=$($vmFilm.Ratios | ConvertTo-Json -Compress) widths=[$($vmFilm.Widths -join ',')]"
    try { Save-FullScreenshot (Shot 'task14-02-ctrl2-filmstrip.png') } catch {}

    # Ctrl+1 back to thumbnails (keybd from current focus).
    Chord-Press (Vk-ForChar '1')
    Start-Sleep -Milliseconds 1200
    $vmThumb = Get-ActiveViewMode
    $note += "afterCtrl1 bold=$($vmThumb.Bold) ratios=$($vmThumb.Ratios | ConvertTo-Json -Compress) maxTileW=$($vmThumb.MaxTileW) widths=[$($vmThumb.Widths -join ',')]"
    try { Save-FullScreenshot (Shot 'task14-03-ctrl1-thumbnail.png') } catch {}

    $thumbOk = ($vmThumb.Bold -eq 'thumb')
    # Positive control is the Ctrl+D leg below (letter chord from
    # search focus); if film failed in all attempts while the
    # control works, the digit-chord failure is app/webview-side.
    $gateView = if ($filmOk -and $thumbOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'view-switch-ctrl2-ctrl1' $gateView "ctrl2 attempts [$($filmAttempts -join '; ')] filmOk=$filmOk finalMaxTileW=$($vmFilm.MaxTileW) bold=$($vmFilm.Bold) | ctrl1 thumbnail: maxTileW=$($vmThumb.MaxTileW) bold=$($vmThumb.Bold) ok=$thumbOk (screenshots task14-02/03; run1 UIA-SetFocus attempt also failed, see report)"

    # Digit-chord repeatability (fix wave P2): two more full
    # cycles so Ctrl+1/Ctrl+2/Ctrl+7 each have >=3 recorded
    # attempts in this committed script (core leg above + these
    # cycles + the series below), each checked by bold state.
    $digitCycleNotes = @()
    $digitRepeatOk = $true
    for ($cyc = 1; $cyc -le 2; $cyc++) {
        Chord-Press (Vk-ForChar '2')
        Start-Sleep -Milliseconds 900
        $vmC = Get-ActiveViewMode
        $okCyc = ($vmC.Bold -eq 'film')
        if (-not $okCyc) { $digitRepeatOk = $false }
        $digitCycleNotes += "c$cyc-ctrl2 bold=$($vmC.Bold) ok=$okCyc"
        Chord-Press (Vk-ForChar '1')
        Start-Sleep -Milliseconds 900
        $vmC = Get-ActiveViewMode
        $okCyc = ($vmC.Bold -eq 'thumb')
        if (-not $okCyc) { $digitRepeatOk = $false }
        $digitCycleNotes += "c$cyc-ctrl1after2 bold=$($vmC.Bold) ok=$okCyc"
        Chord-Press (Vk-ForChar '7')
        Start-Sleep -Milliseconds 900
        $vmC = Get-ActiveViewMode
        $okCyc = ($vmC.Bold -eq 'clips')
        if (-not $okCyc) { $digitRepeatOk = $false }
        $digitCycleNotes += "c$cyc-ctrl7 bold=$($vmC.Bold) ok=$okCyc"
        Chord-Press (Vk-ForChar '1')
        Start-Sleep -Milliseconds 900
        $vmC = Get-ActiveViewMode
        $okCyc = ($vmC.Bold -eq 'thumb')
        if (-not $okCyc) { $digitRepeatOk = $false }
        $digitCycleNotes += "c$cyc-ctrl1after7 bold=$($vmC.Bold) ok=$okCyc"
    }
    $note += "digitCycles $($digitCycleNotes -join '; ') repeatOk=$digitRepeatOk"

    # P2 extension: Ctrl+3..6 (resolve to no-op arms by design;
    # bold must stay on thumb) then Ctrl+7 = showClips. Record
    # rect-scale stability (zoom side effect would scale element
    # rects) and the Ctrl+7 mode.
    $p2Notes = @()
    $p2InertOk = $true
    foreach ($d in @('3', '4', '5', '6')) {
        Chord-Press (Vk-ForChar $d)
        Start-Sleep -Milliseconds 800
        $vmNow = Get-ActiveViewMode
        $inertNow = ($vmNow.Bold -eq 'thumb')
        if (-not $inertNow) { $p2InertOk = $false }
        $p2Notes += "ctrl$d bold=$($vmNow.Bold) inertOk=$inertNow maxTileW=$($vmNow.MaxTileW)"
    }
    Chord-Press (Vk-ForChar '7')
    Start-Sleep -Milliseconds 900
    $vmClips = Get-ActiveViewMode
    $ctrl7Ok = ($vmClips.Bold -eq 'clips')
    $p2Notes += "ctrl7 bold=$($vmClips.Bold) clipsOk=$ctrl7Ok"
    [void][Win32T14]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task14-04-ctrl7-clips.png') } catch {}
    Chord-Press (Vk-ForChar '1')
    Start-Sleep -Milliseconds 900
    $se1 = Find-SearchEdit
    $searchRectAfter = $null
    if ($null -ne $se1) { $r1 = $se1.Current.BoundingRectangle; $searchRectAfter = [int]$r1.Width }
    $scaleStable = ($null -ne $searchRectBefore -and $null -ne $searchRectAfter -and [Math]::Abs($searchRectAfter - $searchRectBefore) -le 3)
    $note += "p2series $($p2Notes -join '; ') searchWidthAfter=$searchRectAfter scaleStable=$scaleStable ctrl7Bold=$($vmClips.Bold)"
    # P2 final verdict after the Ctrl+0 leg below. Includes the
    # Ctrl+7 term (fix wave): the pre-fix gate excluded it.
    $script:P2SeriesOk = $scaleStable -and $filmOk -and $thumbOk -and $ctrl7Ok -and $digitRepeatOk -and $p2InertOk
    $script:P2Ctrl7Ok = $ctrl7Ok
    $p2ChordsResult = if ($ctrl7Ok -and $scaleStable -and $digitRepeatOk -and $p2InertOk) { 'PASS' } else { 'FAIL' }
    Log-Step 'p2-view-chords' $p2ChordsResult "Ctrl+3..6 inert-by-design (no-op arms, bold stays thumb: $p2InertOk), Ctrl+7 bold=$($vmClips.Bold) clipsOk=$ctrl7Ok, digitCyclesOk=$digitRepeatOk (attempts in digitCycles note), search width $($searchRectBefore)->$searchRectAfter stable=$scaleStable"

    # ================= Core Ctrl+D dark flip =================
    $darkBefore = Get-DarkToggle
    Chord-Press (Vk-ForChar 'd')
    $darkOk = Poll-FileCond 12 { (Get-DarkToggle) -eq (-not $darkBefore) }
    $darkAfter = Get-DarkToggle
    $gateDark = if ($darkOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'ctrl-d-dark-persisted' $gateDark "darkBefore=$darkBefore darkAfter=$darkAfter persistedToCopy=$darkOk"
    Log-Step 'ctrl-d-dark' $gateDark "toggled $darkBefore -> $darkAfter"
    try { Save-FullScreenshot (Shot 'task14-05-after-ctrl-d.png') } catch {}

    # ================= P1 + Settings toggle via Ctrl+O =================
    # Focus the search input (mouse click), then Ctrl+O WITHOUT
    # any further click/focus. Then, still without clicking,
    # Ctrl+D and Ctrl+O again.
    $clickHow = Click-SearchEdit
    $note += "p1 preClick $clickHow"
    Chord-Press (Vk-ForChar 'o')
    $settingsOpened = Wait-Editor 15
    $note += "p1 afterCtrlO editorPresent=$settingsOpened focused=$(Get-FocusedElementName)"
    try { Save-FullScreenshot (Shot 'task14-06-settings-via-ctrl-o.png') } catch {}
    if (-not $settingsOpened) {
        $null = Dump-UIA 'p1-settings-not-opened'
        Log-Gate 'p1-focus-retention' 'FAIL' "Ctrl+O from search focus did NOT open Settings within 15s (focused=$(Get-FocusedElementName)); fallback via Settings button for continuation"
        $probeP1 = 'FAIL'
        $gateSettingsToggle = 'FAIL'
        $root = Get-Root
        if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings button fallback invoke failed" }
        if (-not (Wait-Editor 15)) { throw "Settings editor never appeared (Ctrl+O and button both failed)" }
        $note += "p1 fallback settings button opened editor"
    } else {
        # WITHOUT clicking/focusing anything:
        $darkPreP1 = Get-DarkToggle
        Chord-Press (Vk-ForChar 'd')
        $p1CtrlDOk = Poll-FileCond 8 { (Get-DarkToggle) -ne $darkPreP1 }
        $darkPostP1 = Get-DarkToggle
        $note += "p1 ctrlD-no-click darkBefore=$darkPreP1 darkAfter=$darkPostP1 dispatched=$p1CtrlDOk focused=$(Get-FocusedElementName)"
        try { Save-FullScreenshot (Shot 'task14-07-p1-ctrl-d-in-settings.png') } catch {}
        # Still without clicking: Ctrl+O should return Home.
        Chord-Press (Vk-ForChar 'o')
        $backHomeGrid = $null
        for ($i = 0; $i -lt 25 -and $null -eq $backHomeGrid; $i++) {
            Start-Sleep -Milliseconds 400
            try {
                $rNow = Get-Root
                if ($rNow -and -not (Test-EditorPresent)) { $backHomeGrid = Test-TextPresent $rNow $NeedleGrid1 }
            } catch {}
        }
        $p1CloseOk = ($null -ne $backHomeGrid)
        $note += "p1 ctrlO-close-no-click grid=[$backHomeGrid] focused=$(Get-FocusedElementName)"
        try { Save-FullScreenshot (Shot 'task14-08-p1-after-ctrl-o-close.png') } catch {}
        if ($p1CtrlDOk -and $p1CloseOk) {
            $probeP1 = 'PASS'
            $gateSettingsToggle = 'PASS'
            Log-Gate 'p1-focus-retention' 'PASS' "from search focus: Ctrl+O opened Settings; WITHOUT clicking Ctrl+D dispatched (dark $darkPreP1->$darkPostP1 persisted) and Ctrl+O returned Home (grid=[$backHomeGrid])"
        } else {
            $probeP1 = 'FAIL'
            $gateSettingsToggle = if ($p1CloseOk) { 'PASS' } else { 'FAIL' }
            Log-Gate 'p1-focus-retention' 'FAIL' "ctrlDDispatched=$p1CtrlDOk (dark $darkPreP1->$darkPostP1) ctrlOCloseDispatched=$p1CloseOk grid=[$backHomeGrid]; focus after screen switch lost (see dump)"
            $null = Dump-UIA 'p1-focus-lost'
            if (-not $p1CloseOk) {
                $note += "p1 fallback: returning Home via Persons->BackToHome (mouse)"
                $fb = Return-Home-FromSettings $NeedleGrid1
                $note += "p1 fallbackHome grid=[$fb]"
            }
        }
        if ($gateSettingsToggle -eq 'FAIL-DEAD') { $gateSettingsToggle = 'FAIL' }
    }
    if ($probeP1 -eq 'FAIL-DEAD') { $probeP1 = 'FAIL' }
    if ($gateSettingsToggle -eq 'FAIL-DEAD') { $gateSettingsToggle = 'FAIL' }
    Log-Gate 'settings-toggle-ctrl-o' $gateSettingsToggle "open via Ctrl+O from search focus + close via Ctrl+O (no click); see P1 gate for sub-legs"

    # ================= Query set -> Ctrl+0 clears (+P2 Ctrl+0) =================
    $gridNow = Wait-Text (Get-Root) $NeedleGrid1 15
    if ($null -eq $gridNow) { throw "grid not present before query leg: [$gridNow]" }
    $seBefore0 = Find-SearchEdit
    $widthBefore0 = if ($null -ne $seBefore0) { [int]$seBefore0.Current.BoundingRectangle.Width } else { 0 }
    $typeHow = Type-IntoSearch $QueryText
    $grid0 = Wait-Text (Get-Root) $NeedleGrid0 12
    $valSet = Get-SearchValue
    $note += "querySet how=$typeHow value=[$valSet] grid0=[$grid0] widthBefore0=$widthBefore0"
    if ($null -eq $grid0) { throw "query did not filter grid to 0..0 (value=[$valSet])" }
    Save-FullScreenshot (Shot 'task14-09-query-set.png')
    Chord-Press (Vk-ForChar '0')
    $cleared = Poll-FileCond 12 {
        $v = Get-SearchValue
        ($v -eq '') -and ($null -ne (Test-TextPresent (Get-Root) $NeedleGrid1))
    }
    Start-Sleep -Milliseconds 600
    $valAfter0 = Get-SearchValue
    $gridBack = Test-TextPresent (Get-Root) $NeedleGrid1
    $seAfter0 = Find-SearchEdit
    $widthAfter0 = if ($null -ne $seAfter0) { [int]$seAfter0.Current.BoundingRectangle.Width } else { 0 }
    $ctrl0ScaleOk = [Math]::Abs($widthAfter0 - $widthBefore0) -le 3
    $gateQueryClear = if ($cleared -and $valAfter0 -eq '') { 'PASS' } else { 'FAIL' }
    Log-Gate 'query-clear-ctrl0' $gateQueryClear "query=[$valSet] grid0=true; after Ctrl+0 value=[$valAfter0] grid=[$gridBack] cleared=$cleared searchWidth $widthBefore0->$widthAfter0 scaleStable=$ctrl0ScaleOk (screenshot task14-09-query-set.png)"
    Log-Step 'ctrl0-clear' $gateQueryClear "value cleared=$cleared"
    try { Save-FullScreenshot (Shot 'task14-10-after-ctrl0.png') } catch {}

    $probeP2 = if ($script:P2SeriesOk -and $ctrl0ScaleOk -and ($valAfter0 -eq '')) { 'PASS' } else { 'FAIL' }
    Log-Gate 'p2-prevent-default' $probeP2 "Ctrl+1..7 seriesOk=$($script:P2SeriesOk) ctrl7ClipsOk=$($script:P2Ctrl7Ok) (3-6 no-op arms by design); Ctrl+0 cleared=$cleared scaleStable=$ctrl0ScaleOk widths $widthBefore0->$widthAfter0; no webview zoom scale change observed across series"

    # ================= P6: hub-open query parity (informational) =================
    try {
        $typeHow6 = Type-IntoSearch $QueryText
        $grid06 = Wait-Text (Get-Root) $NeedleGrid0 12
        $val06 = Get-SearchValue
        $note += "p6 querySet how=$typeHow6 value=[$val06] grid0=[$grid06]"
        $dlg6 = Open-HubViaDialog $proc $hub2
        $gridAfterHub2 = $null
        $deadline6 = (Get-Date).AddSeconds(25)
        while ((Get-Date) -lt $deadline6 -and $null -eq $gridAfterHub2) {
            Start-Sleep -Milliseconds 500
            try {
                $r6 = Get-Root
                $gridAfterHub2 = Test-TextPresent $r6 $NeedleGrid0
                if ($null -eq $gridAfterHub2) { $gridAfterHub2 = Test-TextPresent $r6 $NeedleGrid1 }
            } catch {}
        }
        Start-Sleep -Milliseconds 800
        $valAfterHub2 = Get-SearchValue
        $persists = ($valAfterHub2 -eq $QueryText)
        $probeP6 = if ($persists) { 'INFO-PERSISTS' } else { 'INFO-CLEARED' }
        Log-Gate 'p6-hub-open-query-parity' $probeP6 "informational: set query [$val06] on hub1 (grid0=[$grid06]), opened hub2 copy via header dialog (dialogs=$dlg6); after open grid=[$gridAfterHub2] searchValue=[$valAfterHub2] persists=$persists"
        Save-FullScreenshot (Shot 'task14-11-p6-hub2-opened.png')
        # Clear the query again for the remaining legs.
        $null = Click-SearchEdit
        Chord-Press (Vk-ForChar '0')
        $null = Poll-FileCond 12 { (Get-SearchValue) -eq '' }
        $note += "p6 cleanup ctrl0 value=[$(Get-SearchValue)] grid1=[$(Test-TextPresent (Get-Root) $NeedleGrid1)]"
    } catch {
        $probeP6 = 'INFO-ERROR'
        Log-Gate 'p6-hub-open-query-parity' 'INFO-ERROR' "exception: $_ (continuing; ensure Home grid)"
        $note += "p6 exception: $_"
        try {
            $null = Click-SearchEdit
            Chord-Press (Vk-ForChar '0')
            Start-Sleep -Milliseconds 800
        } catch {}
        $gNow = Wait-Text (Get-Root) $NeedleGrid1 15
        $note += "p6 recovery grid1=[$gNow]"
        if ($null -eq $gNow) { throw "grid not recoverable after P6 failure" }
    }

    # ================= Enter Settings for editor legs =================
    $enterHow = Ensure-SettingsScreen 'editor-entry'
    $note += "editorEntry $enterHow"
    if (-not (Wait-Editor 10)) { throw "shortcuts editor not present after entering Settings ($enterHow)" }
    $null = Dump-UIA 'settings-editor-open'
    # Quit rows must be disabled (Task 3).
    $quitW = @(Find-ButtonsExact (Get-Root) 'shortcut quit (w)')
    $quitQ = @(Find-ButtonsExact (Get-Root) 'shortcut quit (q)')
    $quitInfo = "w found=$($quitW.Count) enabled=$(if($quitW.Count -ge 1){$quitW[0].Current.IsEnabled}else{'na'}) q found=$($quitQ.Count) enabled=$(if($quitQ.Count -ge 1){$quitQ[0].Current.IsEnabled}else{'na'})"
    $note += "quitChips $quitInfo"
    Save-FullScreenshot (Shot 'task14-12-settings-editor.png')

    # ================= P3: capture leak (Ctrl+D on toggleSettings chip) =================
    try {
        $r1 = Ensure-Binding 'toggleSettings' 'o' 'p3-pre'
        $r2 = Ensure-Binding 'darkMode' 'd' 'p3-pre'
        $darkPreP3 = Get-DarkToggle
        $note += "p3 pre: $r1; $r2 darkBefore=$darkPreP3 $(Describe-Shortcuts)"
        $armHow = Click-Chip 'toggleSettings'
        $blueArm = Get-ChipBlueScore 'toggleSettings'
        $note += "p3 arm $armHow blueScore=$blueArm"
        Chord-Press (Vk-ForChar 'd')
        # Poll disk transitions for 3s: a transient bind followed
        # by overwrite (stale-snapshot race) would show up here,
        # vs never-bound (handler never consumed the chord).
        $p3Poll = @()
        for ($pi = 0; $pi -lt 10; $pi++) {
            Start-Sleep -Milliseconds 300
            $p3Poll += "t$($pi*300)ms:d=$((Get-ShortcutActionForKey 'd'))/dark=$((Get-DarkToggle))"
        }
        $note += "p3 diskPolls $($p3Poll -join ' ')"
        Start-Sleep -Milliseconds 400
        $dActionP3 = Get-ShortcutActionForKey 'd'
        $darkPostP3 = Get-DarkToggle
        $stillSettingsP3 = Test-EditorPresent
        $bindOk = ($dActionP3 -eq 'toggleSettings')
        $noFlip = ($darkPostP3 -eq $darkPreP3)
        $probeP3 = if ($bindOk -and $noFlip) { 'PASS' } else { 'FAIL' }
        Log-Gate 'p3-capture-leak' $probeP3 "armed toggleSettings chip (blueScore=$blueArm), pressed Ctrl+D: disk d->$dActionP3 bindOk=$bindOk dark $darkPreP3->$darkPostP3 noToggle=$noFlip stillOnSettings=$stillSettingsP3 (capture consumed chord without leak)"
        try { Save-FullScreenshot (Shot 'task14-13-p3-after-ctrl-d.png') } catch {}
        # Restore defaults for the involved actions + dark state.
        if (-not (Test-EditorPresent)) {
            $note += "p3 restore: editor not present (leak side effect?); re-entering settings"
            $note += Ensure-SettingsScreen 'p3-restore-entry'
        }
        $note += Ensure-Binding 'toggleSettings' 'o' 'p3-restore'
        $note += Ensure-Binding 'darkMode' 'd' 'p3-restore'
        $note += Ensure-Dark $darkPreP3 'p3-restore'
        $note += "p3 restored: $(Describe-Shortcuts) dark=$(Get-DarkToggle)"
    } catch {
        $probeP3 = 'FAIL'
        Log-Gate 'p3-capture-leak' 'FAIL' "exception during P3: $_ (restore attempted best-effort)"
        $note += "p3 exception: $_"
        try {
            $note += Ensure-SettingsScreen 'p3-error-recovery'
            $note += Ensure-Binding 'toggleSettings' 'o' 'p3-error-restore'
            $note += Ensure-Binding 'darkMode' 'd' 'p3-error-restore'
        } catch { $note += "p3 error-restore failed: $_" }
    }

    # ================= P5: focus-escape (arm, click heading, press e) =================
    try {
        $note += Ensure-Binding 'darkMode' 'd' 'p5-pre'
        $armHow5 = Click-Chip 'darkMode'
        $blue5 = Get-ChipBlueScore 'darkMode'
        $heading = @(Find-TextsExact (Get-Root) $TxtShortcutHeading)
        if ($heading.Count -lt 1) { throw "shortcuts heading text not found for P5 click" }
        $null = Scroll-IntoView $heading[0]
        Start-Sleep -Milliseconds 500
        $heading = @(Find-TextsExact (Get-Root) $TxtShortcutHeading)
        $headClick = Click-ElementCenter $heading[0]
        Start-Sleep -Milliseconds 600
        $focusAfterHead = Get-FocusedElementName
        $blue5AfterHead = Get-ChipBlueScore 'darkMode'
        $note += "p5 arm $armHow5 blue=$blue5 headingClick=$headClick focusAfterHeading=[$focusAfterHead] blueAfterHeading=$blue5AfterHead"
        try { Save-FullScreenshot (Shot 'task14-14-p5-heading-clicked.png') } catch {}
        Key-Press (Vk-ForChar 'e')
        Start-Sleep -Milliseconds 1400
        $keysAfterP5 = @(Get-ShortcutKeysForAction 'darkMode')
        $eActionP5 = Get-ShortcutActionForKey 'e'
        $seen = ($keysAfterP5.Count -eq 1 -and $keysAfterP5[0] -eq 'e')
        $blueAfterE = Get-ChipBlueScore 'darkMode'
        $probeP5 = if ($seen) { 'PASS' } else { 'FAIL' }
        Log-Gate 'p5-focus-escape' $probeP5 "armed darkMode (blue=$blue5), clicked heading text ($headClick, focus=[$focusAfterHead], blueAfterHeading=$blue5AfterHead), pressed e: captureSeen=$seen darkKeys=[$($keysAfterP5 -join ',')] e->$eActionP5 blueAfterE=$blueAfterE"
        try { Save-FullScreenshot (Shot 'task14-15-p5-after-e.png') } catch {}
        # Cleanup: click chip + Esc to disarm if still armed; restore d.
        $note += Disarm-Capture 'darkMode' 'p5-cleanup'
        $note += Ensure-Binding 'darkMode' 'd' 'p5-restore'
    } catch {
        $probeP5 = 'FAIL'
        Log-Gate 'p5-focus-escape' 'FAIL' "exception during P5: $_"
        $note += "p5 exception: $_"
        try {
            $note += Ensure-SettingsScreen 'p5-error-recovery'
            $note += Ensure-Binding 'darkMode' 'd' 'p5-error-restore'
        } catch { $note += "p5 error-restore failed: $_" }
    }

    # ================= P4: Space / Enter / Esc re-arm probes =================
    foreach ($leg in @('space', 'enter', 'esc')) {
        $gateName = "p4-$leg-rearm"
        $legLabel = if ($leg -eq 'space') { 'Space' } elseif ($leg -eq 'enter') { 'Enter' } else { 'Esc' }
        try {
            $note += Ensure-Binding 'darkMode' 'd' "p4-$leg-pre"
            $armHowL = Click-Chip 'darkMode'
            $blueBefore = Get-ChipBlueScore 'darkMode'
            if ($leg -eq 'space') { Key-Press 0x20 } elseif ($leg -eq 'enter') { Key-Press 0x0D } else { Key-Press 0x1B }
            Start-Sleep -Milliseconds 1100
            $blueAfter = Get-ChipBlueScore 'darkMode'
            $focusAfterLeg = Get-FocusedElementName
            $note += "p4-$leg arm $armHowL blueBefore=$blueBefore blueAfterKey=$blueAfter focus=[$focusAfterLeg]"
            try { Save-FullScreenshot (Shot ("task14-16-p4-" + $leg + "-after.png")) } catch {}
            # Functional discriminator: press `e`. If capture is
            # (re-)armed, e binds to darkMode (d->e move on disk);
            # if capture ended cleanly, e is inert (d stays).
            Key-Press (Vk-ForChar 'e')
            Start-Sleep -Milliseconds 1200
            $keysAfterLeg = @(Get-ShortcutKeysForAction 'darkMode')
            $boundViaLetter = ($keysAfterLeg.Count -eq 1 -and $keysAfterLeg[0] -eq 'e')
            $reArmed = ($blueAfter -gt 60) -or $boundViaLetter
            $res = if ($reArmed) { 'FAIL' } else { 'PASS' }
            if ($leg -eq 'space') { $probeP4Space = $res } elseif ($leg -eq 'enter') { $probeP4Enter = $res } else { $probeP4Esc = $res }
            Log-Gate $gateName $res "armed darkMode blueBefore=$blueBefore; pressed $legLabel`: blueAfter=$blueAfter (>60 = still/re-armed highlight) focus=[$focusAfterLeg]; letter discriminator e: darkKeys=[$($keysAfterLeg -join ',')] boundViaLetter=$boundViaLetter"
            $null = Dump-UIA ("p4-" + $leg + "-after")
            $note += Disarm-Capture 'darkMode' "p4-$leg-cleanup"
            $note += Ensure-Binding 'darkMode' 'd' "p4-$leg-restore"
        } catch {
            if ($leg -eq 'space') { $probeP4Space = 'FAIL' } elseif ($leg -eq 'enter') { $probeP4Enter = 'FAIL' } else { $probeP4Esc = 'FAIL' }
            Log-Gate $gateName 'FAIL' "exception during P4-$leg`: $_"
            $note += "p4-$leg exception: $_"
            try {
                $note += Ensure-SettingsScreen "p4-$leg-error-recovery"
                $note += Ensure-Binding 'darkMode' 'd' "p4-$leg-error-restore"
            } catch { $note += "p4-$leg error-restore failed: $_" }
        }
    }

    # ================= Core editor rebind: darkMode d -> e =================
    $note += Ensure-Binding 'darkMode' 'd' 'core-rebind-pre'
    $armCore = Click-Chip 'darkMode'
    $blueCore = Get-ChipBlueScore 'darkMode'
    $note += "coreRebind arm $armCore blue=$blueCore"
    Key-Press (Vk-ForChar 'e')
    $rebindOk = Poll-FileCond 15 {
        (Get-ShortcutActionForKey 'e') -eq 'darkMode' -and
        ($null -eq (Get-ShortcutActionForKey 'd')) -and
        (@(Get-ShortcutKeysForAction 'darkMode').Count -eq 1)
    }
    $eAction = Get-ShortcutActionForKey 'e'
    $dAction = Get-ShortcutActionForKey 'd'
    $gateRebind = if ($rebindOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'editor-rebind-d-to-e' $gateRebind "clicked darkMode chip (blue=$blueCore), pressed e: disk e->$eAction d->$dAction persisted=$rebindOk $(Describe-Shortcuts)"
    Log-Step 'editor-rebind' $gateRebind "e->darkMode present, no d entry: $rebindOk"
    Save-FullScreenshot (Shot 'task14-17-rebound-e.png')
    if (-not $rebindOk) { throw "core rebind d->e did not persist (see editor-rebind gate)" }

    # ================= Ctrl+E fires; Ctrl+D inert =================
    $darkPreE = Get-DarkToggle
    Chord-Press (Vk-ForChar 'e')
    $ctrlEOk = Poll-FileCond 12 { (Get-DarkToggle) -ne $darkPreE }
    $darkPostE = Get-DarkToggle
    $gateCtrlE = if ($ctrlEOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'ctrl-e-fires-dark' $gateCtrlE "Ctrl+E after rebind: dark $darkPreE->$darkPostE flipped=$ctrlEOk"
    try { Save-FullScreenshot (Shot 'task14-18-after-ctrl-e.png') } catch {}

    $darkPreD = Get-DarkToggle
    Chord-Press (Vk-ForChar 'd')
    Start-Sleep -Milliseconds 1800
    $darkPostD = Get-DarkToggle
    $dInertOk = ($darkPostD -eq $darkPreD) -and ((Get-ShortcutActionForKey 'e') -eq 'darkMode')
    $gateCtrlDInert = if ($dInertOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'ctrl-d-inert-after-rebind' $gateCtrlDInert "Ctrl+D after rebind: dark $darkPreD->$darkPostD unchanged=$($darkPostD -eq $darkPreD) eStillBound=$((Get-ShortcutActionForKey 'e') -eq 'darkMode')"

    # ================= q rebind attempt rejected =================
    $preQ = Describe-Shortcuts
    $armQ = Click-Chip 'darkMode'
    Key-Press (Vk-ForChar 'q')
    Start-Sleep -Milliseconds 1500
    $postQ = Describe-Shortcuts
    $qOk = ((Get-ShortcutActionForKey 'e') -eq 'darkMode') -and ((Get-ShortcutActionForKey 'q') -eq 'quit')
    $gateQReject = if ($qOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'q-rebind-rejected' $gateQReject "armed darkMode ($armQ), pressed q: e->$((Get-ShortcutActionForKey 'e')) q->$((Get-ShortcutActionForKey 'q')) unchanged=$qOk pre=[$preQ] post=[$postQ]"
    Save-FullScreenshot (Shot 'task14-19-q-rejected.png')

    # ================= Same-key (e) press removes binding =================
    $armRemove = Click-Chip 'darkMode'
    Key-Press (Vk-ForChar 'e')
    $removeOk = Poll-FileCond 15 { @(Get-ShortcutKeysForAction 'darkMode').Count -eq 0 }
    $gateSameKeyRemove = if ($removeOk) { 'PASS' } else { 'FAIL' }
    $keysAfterRemove = @(Get-ShortcutKeysForAction 'darkMode')
    Log-Gate 'same-key-e-removes-binding' $gateSameKeyRemove "armed darkMode ($armRemove), pressed e again: darkModeKeys=[$($keysAfterRemove -join ',')] removed=$removeOk $(Describe-Shortcuts)"
    Log-Step 'same-key-removal' $gateSameKeyRemove "binding removed=$removeOk"
    Save-FullScreenshot (Shot 'task14-20-binding-removed.png')

    # ================= Ctrl+W LAST: clean exit =================
    $darkFinal = Get-DarkToggle
    $note += "preCtrlW dark=$darkFinal focused=$(Get-FocusedElementName) $(Describe-Shortcuts)"
    Save-FullScreenshot (Shot 'task14-21-before-ctrl-w.png')
    $proc.Refresh()
    Chord-Press (Vk-ForChar 'w')
    $exitedOk = Wait-Exited $proc 25
    $exitCode = try { $proc.ExitCode } catch { 'na' }
    $note += "ctrlW exited=$exitedOk exitCode=$exitCode"
    if ($exitedOk) {
        $gateCtrlW = 'PASS'
        Log-Gate 'ctrl-w-clean-exit' 'PASS' "Ctrl+W LAST: process exited within 25s exitCode=$exitCode through veto path; settings COPY shortcuts object on disk: $(Describe-Shortcuts)"
        $script:CurProc = $null
        $script:Hwnd = [IntPtr]::Zero
    } else {
        $gateCtrlW = 'FAIL'
        Log-Gate 'ctrl-w-clean-exit' 'FAIL' "Ctrl+W did not exit within 25s (exitCode=$exitCode); falling back to X close to avoid leaving the process running"
        $xHow = Click-CloseX $script:Hwnd
        $exitedX = Wait-Exited $proc 20
        $note += "ctrlW fallback X: $xHow exited=$exitedX"
        if (-not $exitedX) { throw "process did not exit after Ctrl+W nor fallback X" }
        $script:CurProc = $null
        $script:Hwnd = [IntPtr]::Zero
    }
    Log-Step 'ctrl-w-exit' $gateCtrlW "exited=$exitedOk"

    $corePass = ($gateView -eq 'PASS') -and ($gateDark -eq 'PASS') -and ($gateSettingsToggle -eq 'PASS') -and
                ($gateQueryClear -eq 'PASS') -and ($gateRebind -eq 'PASS') -and ($gateCtrlE -eq 'PASS') -and
                ($gateCtrlDInert -eq 'PASS') -and ($gateQReject -eq 'PASS') -and ($gateSameKeyRemove -eq 'PASS') -and
                ($gateCtrlW -eq 'PASS')
} catch {
    $note += "FATAL: $_"
    Write-Output "FATAL: $_"
    # Best-effort termination so no app process is left behind.
    try {
        if ($null -ne $script:CurProc -and $script:Hwnd -ne [IntPtr]::Zero) {
            $procNow = $script:CurProc
            $procNow.Refresh()
            if (-not $procNow.HasExited) {
                Ensure-Foreground
                Chord-Press (Vk-ForChar 'w')
                if (-not (Wait-Exited $procNow 10)) {
                    $null = Click-CloseX $script:Hwnd
                    $null = Wait-Exited $procNow 10
                }
            }
            $script:CurProc = $null
            $script:Hwnd = [IntPtr]::Zero
        }
    } catch { $note += "fatal-cleanup failed: $_" }
}

# ---- SHA guards after ----
try {
    $vcHubShaAfter = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaAfter = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $guardOk = ($vcHubShaAfter -eq $KnownHubSha) -and ($vcSettingsShaAfter -eq $vcSettingsShaBefore)
    $note += "vcHubShaAfter=$vcHubShaAfter vcSettingsShaAfter=$vcSettingsShaAfter guardOk=$guardOk"
    $finalFiles = @(Get-ChildItem $ExactInput -File)
    $note += "spikeListingAfter files=$($finalFiles.Count) mp4s=$(@($finalFiles | Where-Object { $_.Extension -eq '.mp4' }).Count) names=$(($finalFiles | ForEach-Object { $_.Name }) -join '|')"
    if (@($finalFiles | Where-Object { $_.Extension -eq '.mp4' }).Count -ne 2) { $guardOk = $false }
} catch {
    $note += "guardAfterCheckFailed: $_"
}
if (-not $guardOk) { $corePass = $false }
$pass = $corePass -and $guardOk

$entry = [ordered]@{
    journey = 'task14-shortcuts'
    pass = $pass
    corePass = $corePass
    gates = ($gateResults -join '; ')
    probes = "P1=$probeP1 P2=$probeP2 P3=$probeP3 P4space=$probeP4Space P4enter=$probeP4Enter P4esc=$probeP4Esc P5=$probeP5 P6=$probeP6"
    guardOk = $guardOk
    notes = ($note -join '; ')
}
$line = $entry | ConvertTo-Json -Compress
Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
Write-Output $line
Write-Output "SUMMARY pass=$pass corePass=$corePass guardOk=$guardOk"
Write-Output "PROBES P1=$probeP1 P2=$probeP2 P3=$probeP3 P4space=$probeP4Space P4enter=$probeP4Enter P4esc=$probeP4Esc P5=$probeP5 P6=$probeP6"
Write-Output "GATES:"
foreach ($g in $gateResults) { Write-Output "  $g" }
if ($pass) { exit 0 } else { exit 1 }
