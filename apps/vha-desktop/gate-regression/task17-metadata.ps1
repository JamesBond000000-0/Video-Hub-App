# Task 17 (Phase 3 slice 9): GUI verification of metadata editing
# (stars, year, notes, rename + collision, Ctrl+Shift defaultScreen,
# thumbnail replace via picker, metaShowBitrate/showVideoNotes
# toggles, notes-textarea seeding on selection switch) on throwaway
# fixture COPIES.
#
# Fixture: a wizard-created hub from COPIES of the two designated
# dioxus-spike-videos mp4s placed FLAT in a fresh temp source dir
# (so rename legs can only ever touch those copies; the collision
# target sits in the same folder). The spike folder itself is only
# LISTED and READ (copied); listing + per-file SHA asserted
# before/after. The app runs against a fresh temp portable settings
# COPY via PORTABLE_EXECUTABLE_DIR. After the wizard import the
# copy hub inputDirs is asserted to be exactly the scenario source
# dir string.
#
# Journey (single launch, all gates recorded PASS/FAIL honestly;
# infrastructure failures throw). Every persisted claim is verified
# by RE-READING the copy hub .vha2 from disk, matched by hash:
#   (1) stars: select A, click the 4.5 star button => disk
#       stars==4.5; click 4.5 again => disk 0.5.
#   (2) year: click empty year input (click-fill-2000 observed via
#       ValuePattern, recorded), type 1999 + Enter => disk
#       year==1999; clear + commit => field ABSENT on disk.
#   (setup) Settings showVideoNotes ON (persisted to the settings
#       COPY) so the notes textarea exists for leg 3.
#   (3) notes: type text into the textarea, blur => disk
#       notes==text.
#   (8) seeding: switch selection to B (textarea shows B's notes,
#       empty) and back to A (shows the typed text) — the Task 2
#       textarea-seeding checklist item.
#   (4) rename: enter cleanName RenamedMeta + Enter => temp source
#       file renamed on disk (old gone, RenamedMeta.mp4 present
#       with identical content hash) + hub JSON fileName/cleanName
#       updated. Collision: rename B to RenamedMeta => friendly
#       error note visible + B file/hub entry unchanged on disk.
#   (5) Ctrl+Shift+click A's thumbnail tile => disk defaultScreen
#       set (modifier delivery recorded); identical second chord
#       clears it (toggle semantics).
#   (6) thumbnail replace: A's details-pane replace button ->
#       native picker -> type the path of B's thumbnail copy file
#       (from the copy hub asset folder) -> confirm => A's
#       thumbnail file mtime/SHA change on disk + tile pixel diff.
#       If picker automation proves infeasible the precise failed
#       step is recorded and the picker is cancelled with Esc.
#   (7) meta toggles: metaShowBitrate OFF baseline (no bitrate row)
#       -> Settings ON (disk) -> bitrate row visible -> OFF ->
#       hidden; showVideoNotes OFF -> textarea hidden -> ON ->
#       visible again (seeding rechecked).
#   Clean X exit; guarded-original SHAs asserted before/after.
# Originals guarded: the guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; the path
# used is logged) must keep SHA-256 2BBF4BD6...04B, and its
# portable/settings.json must stay 49386FF0...24F.
# Downloads\aniota is never opened or scanned.
# Evidence (JSONL + screenshots + UIA dumps) -> task17-out/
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
$StarWord    = JP @(0x30B9,0x30BF,0x30FC)
$YearAria    = JP @(0x5E74)
$NotesAria   = JP @(0x30E1,0x30E2)
$RenameAria  = JP @(0x540D,0x524D,0x3092,0x5909,0x66F4)
$ReplaceBtn  = JP @(0x30B5,0x30E0,0x30CD,0x30A4,0x30EB,0x3092,0x7F6E,0x304D,0x63DB,0x3048,0x308B)
$BitrateWord = JP @(0x30D3,0x30C3,0x30C8,0x30EC,0x30FC,0x30C8)
$ErrExists   = JP @(0x65E2,0x306B,0x5B58,0x5728,0x3057,0x307E,0x3059)
$NeedleGrid2 = '0-2 / 2'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$KnownSettingsSha = '49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F'
$SpikeDir    = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubName     = 'dioxus task17 hub'
$NewCleanName = 'RenamedMeta'
$NotesText   = 'task17 note alpha'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task17-out'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-task17-src'
$HubOut   = Join-Path $env:TEMP 'opencode\dioxus-task17-hub-out'
$HubPath  = Join-Path $HubOut "$HubName.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task17-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task17-metadata-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT17 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T17 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT17 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, int wParam, IntPtr lParam);
}
"@

$script:Hwnd = [IntPtr]::Zero
$script:CurProc = $null
$script:HashA = $null
$script:HashB = $null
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
    $r = New-Object RECT17
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T17]::GetWindowRect($script:Hwnd, [ref]$r) }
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
function Element-Center($el) {
    $r = $el.Current.BoundingRectangle
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = $r.Width; H = $r.Height }
}
function Ensure-Foreground {
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([Win32T17]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T17]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T17]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T17]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T17]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Key-Down([byte]$vk) { [Win32T17]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T17]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Chord-Mouse-Click([int]$x, [int]$y) {
    # Ctrl+Shift held via keybd_event across a real mouse click
    # (task11/task14/task15 keybd precedent extended to the mouse).
    Ensure-Foreground
    Mouse-Move $x $y
    Start-Sleep -Milliseconds 450
    Key-Down 0x11
    Start-Sleep -Milliseconds 150
    Key-Down 0x10
    Start-Sleep -Milliseconds 150
    [Win32T17]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 120
    [Win32T17]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 200
    Key-Up 0x10
    Start-Sleep -Milliseconds 80
    Key-Up 0x11
    Start-Sleep -Milliseconds 600
    return "chordClick=$x,$y"
}
function Raw-Mouse-Click([int]$x, [int]$y) {
    # Mouse click WITHOUT re-foregrounding the main window (dialog
    # interaction must not steal focus back from a native picker).
    [void][Win32T17]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 150
    [Win32T17]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T17]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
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
        if ($null -ne $dlg2) { [void][Win32T17]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
function Get-ProcDialogWindows {
    # Screenshot of any top-level window owned by the app process
    # other than the main window (rfd/IFileDialog hosting varies).
    $out = @()
    if ($null -eq $script:CurProc) { return $out }
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $children = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $children) {
        try {
            if ($el.Current.ProcessId -ne $script:CurProc.Id) { continue }
            if ([IntPtr]$el.Current.NativeWindowHandle -eq $script:Hwnd) { continue }
            $out += $el
        } catch {}
    }
    return $out
}
function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT17
    [void][Win32T17]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T17]::SetForegroundWindow($h)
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
    $visibleAtMax = [Win32T17]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T17]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T17]::SetForegroundWindow($h)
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
    # opens a dialog): Persons screen -> Back to Home (task13/15 path).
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
    # Settings rows (aria = buttonSettings key) + Home filters.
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
function Get-TileTitleRects {
    # Tile title <p> texts in the grid area (left of the details
    # pane), sorted Y then X (task13/15 pattern).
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
    # The Home page scrolls (details-pane focus can leave tile
    # rects at negative Y — run 1: tiles=[] with titles at Y=16).
    # ScrollItemPattern on the matched title text brings it back.
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
            if (Title-Matches "$($el.Current.Name)" "$title") {
                $r = $el.Current.BoundingRectangle
                if ($r.Width -gt 0 -and $r.Height -gt 0) {
                    # Only trust the in-grid title (left of details).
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
        [Win32T17]::mouse_event(0x0800, 0, 0, [uint32]120, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 120
    }
    Start-Sleep -Milliseconds 500
    return "wheelUp=$notches at=$x,$y"
}
function Select-ItemByDiskImage($img, [string]$label) {
    # Click each tile whose title matches the disk item's title
    # until the details pane shows the item's full fileName
    # (task13 pattern; full fileName only appears in details).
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
            # Exhaustive fallback (verified by details fileName, so
            # clicking the wrong tile is harmless): wide tile titles
            # below the rendering line.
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
function Get-SelectedTilePoint([string]$title) {
    # Center of the tile IMAGE above the title whose text matches
    # (real <img> rect if exposed, else derived slot above title).
    # Scroll the matched <img> into view first (run 1 scrolled-page
    # failure: offscreen rects cannot be clicked).
    try {
        $titleRectsAll = @()
        foreach ($el in (Get-AllElements (Get-Root))) {
            try {
                if ($el.Current.ControlType.ProgrammaticName -eq 'ControlType.Text' -and (Title-Matches "$($el.Current.Name)" "$title")) {
                    $r = $el.Current.BoundingRectangle
                    if ($r.Width -gt 0) { $titleRectsAll += @{ Cx = [int]($r.X + $r.Width / 2); Y = [int]$r.Y } }
                }
            } catch {}
        }
        foreach ($img in (Get-TileImages)) {
            $r = $img.Current.BoundingRectangle
            $cx = [int]($r.X + $r.Width / 2)
            foreach ($tr in $titleRectsAll) {
                if ([Math]::Abs($cx - $tr.Cx) -lt 90 -and $r.Y -lt $tr.Y) {
                    $null = Scroll-IntoView $img
                    Start-Sleep -Milliseconds 700
                    break
                }
            }
        }
    } catch {}
    foreach ($img in (Get-TileImages)) {
        try {
            $r = $img.Current.BoundingRectangle
            $cx = [int]($r.X + $r.Width / 2)
            foreach ($t in @(Get-TileTitleRects)) {
                if ((Title-Matches "$($t.Name)" "$title") -and [Math]::Abs($cx - $t.Cx) -lt 90 -and $t.Y -gt $r.Y) {
                    return @{ X = $cx; Y = [int]($r.Y + $r.Height / 2); Via = "img-aligned-title" }
                }
            }
        } catch {}
    }
    foreach ($t in @(Get-TileTitleRects)) {
        if (Title-Matches "$($t.Name)" "$title") {
            # Thumbnail tiles are 232x135 with the caption directly
            # below (task13 derived-slot geometry: img center ~88px
            # above the title top).
            return @{ X = $t.Cx; Y = [int]($t.Y - 88); Via = "derived-from-title" }
        }
    }
    return $null
}
# ---- edit helpers ----
function Find-EditByAria([string]$aria) {
    foreach ($e in (Get-Edits (Get-Root))) {
        try { if ($e.Current.Name -eq $aria) { return $e } } catch {}
    }
    return $null
}
function Wait-EditByAria([string]$aria, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $e = Find-EditByAria $aria
        if ($null -ne $e) { return $e }
        Start-Sleep -Milliseconds 500
    }
    return $null
}
function Find-NotesEl {
    # Textarea is normally ControlType.Edit; fall back to any
    # element carrying the aria name with a ValuePattern.
    $e = Find-EditByAria $NotesAria
    if ($null -ne $e) { return $e }
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            if ($el.Current.Name -eq $NotesAria) {
                $null = $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
                return $el
            }
        } catch {}
    }
    return $null
}
function Wait-NotesEl([int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $e = Find-NotesEl
        if ($null -ne $e) { return $e }
        Start-Sleep -Milliseconds 500
    }
    return $null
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
    # Focus, select-all + delete, then slow char-by-char typing
    # with ValuePattern verification (task11/15 precedent).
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
function Type-IntoElement($el, [string]$text) {
    # Append-style typing for initially-empty fields, with
    # select-all retype on mismatch (task15 pattern).
    $focused = Focus-EditEl $el
    $how = "focus=$focused"
    Type-SlowChars $text
    $valNow = Get-EditValue $el
    if ($valNow -ne $null -and $valNow -ne $text) {
        $how += "+mismatch(val=[$valNow])"
        [System.Windows.Forms.SendKeys]::SendWait('^a')
        Start-Sleep -Milliseconds 250
        Type-SlowChars $text
        $valNow = Get-EditValue $el
        $how += "+retyped(val=[$valNow])"
    } else {
        $how += "+verified(val=[$valNow])"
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
function Find-ThumbFile([string]$hash) {
    $found = @(Get-ChildItem $HubOut -Recurse -File -Filter "$hash.jpg" -ErrorAction SilentlyContinue | Where-Object { $_.Directory.Name -eq 'thumbnails' })
    if ($found.Count -ge 1) { return $found[0].FullName }
    return $null
}

$pass = $false
$corePass = $false
$gateInputDirs = 'FAIL-DEAD'
$gateStars45 = 'FAIL-DEAD'
$gateStars05 = 'FAIL-DEAD'
$gateYearFill = 'FAIL-DEAD'
$gateYear1999 = 'FAIL-DEAD'
$gateYearAbsent = 'FAIL-DEAD'
$gateNotes = 'FAIL-DEAD'
$gateSeeding = 'FAIL-DEAD'
$gateRename = 'FAIL-DEAD'
$gateCollision = 'FAIL-DEAD'
$gateDefaultSet = 'FAIL-DEAD'
$gateDefaultClear = 'FAIL-DEAD'
$gateThumbReplace = 'FAIL-DEAD'
$gateBitrateToggle = 'FAIL-DEAD'
$gateNotesToggle = 'FAIL-DEAD'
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
    $fileA = $designated[0]
    $fileB = @($spikeMp4s | Where-Object { $_.FullName -ne $fileA.FullName })[0]
    foreach ($m in $spikeMp4s) { $spikeShaBefore[$m.FullName] = (Get-FileHash $m.FullName -Algorithm SHA256).Hash }
    $note += "copyA=$($fileA.FullName) size=$($fileA.Length) sha=$($spikeShaBefore[$fileA.FullName])"
    $note += "copyB=$($fileB.FullName) size=$($fileB.Length) sha=$($spikeShaBefore[$fileB.FullName])"

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF...04B value BEFORE journey (asserted)" }
    if ($vcSettingsShaBefore -ne $KnownSettingsSha) { throw "guarded settings SHA differs from known 49386FF0...24F value BEFORE journey (asserted)" }

    # ---- fresh temp source layout: BOTH copies FLAT in SrcDir ----
    # (rename legs can then only ever touch temp copies; the
    # collision target shares the folder, like a real user rename.)
    if (Test-Path $SrcDir) { Remove-Item $SrcDir -Recurse -Force }
    New-Item -ItemType Directory -Path $SrcDir | Out-Null
    Copy-Item $fileA.FullName (Join-Path $SrcDir $fileA.Name)
    Copy-Item $fileB.FullName (Join-Path $SrcDir $fileB.Name)
    $srcListing = @(Get-ChildItem $SrcDir -File | ForEach-Object { "$($_.Name)($($_.Length))" })
    $note += "tempSrc=$SrcDir files=$($srcListing -join '|')"
    if (@(Get-ChildItem $SrcDir -File).Count -ne 2) { throw "temp source does not hold exactly 2 mp4 copies" }
    if (-not (Assert-SpikeShas 'after-copy' $spikeShaBefore)) { throw "spike mp4 SHA changed during temp copy (forbidden)" }
    Log-Step 'spike-layout' 'PASS' "temp source layout flat (both mp4 COPIES); spike originals untouched (listing 2 mp4s, SHAs unchanged)"

    # Fresh portable settings COPY (app never touches the original).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash) metaShowBitrate0=$(Get-SettingToggle $TestSettings 'metaShowBitrate') showVideoNotes0=$(Get-SettingToggle $TestSettings 'showVideoNotes')"
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutFresh=$HubOut hubPath=$HubPath"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch: wizard import =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task17-00-launch.png')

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
    [void][Win32T17]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task17-01-wizard-filled.png') } catch {}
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
    Save-FullScreenshot (Shot 'task17-02-grid2-after-wizard.png')
    $hubNow = (Read-JsonRetry $HubPath 20).Json
    if ($null -eq $hubNow) { throw "copy hub .vha2 not readable after wizard import" }
    $imgs = @($hubNow.images)
    $imgDesc = @($imgs | ForEach-Object { "file=$($_.fileName) hash=$($_.hash) partial=[$($_.partialPath)] clean=[$($_.cleanName)] screens=$($_.screens) starsState=$(Get-DiskFieldState "$($_.hash)" 'stars') yearState=$(Get-DiskFieldState "$($_.hash)" 'year') notesState=$(Get-DiskFieldState "$($_.hash)" 'notes') defaultScreenState=$(Get-DiskFieldState "$($_.hash)" 'defaultScreen')" })
    $note += "diskImages=[$($imgDesc -join '; ')]"
    # inputDirs asserted EXACTLY the scenario source dir.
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
    $note += "hashA=$script:HashA hashB=$script:HashB fileA=$($imgA.fileName) fileB=$($imgB.fileName) screensA=$($imgA.screens) screensB=$($imgB.screens)"

    # ================= (1) Stars 4.5 then 0.5 (disk) =================
    $script:HashA = "$($imgA.hash)"
    $selA1 = Select-ItemByDiskImage $imgA 'A-stars'
    $note += "selectA-stars=$selA1"
    $starBtnName = "$StarWord 4.5"
    $starClick = { param($want)
        for ($tryN = 1; $tryN -le 3; $tryN++) {
            $btns = @(Find-ButtonsByName (Get-Root) $starBtnName)
            if ($btns.Count -lt 1) { Start-Sleep -Milliseconds 600; continue }
            $null = Scroll-IntoView $btns[0]
            Start-Sleep -Milliseconds 300
            $btns = @(Find-ButtonsByName (Get-Root) $starBtnName)
            if ($btns.Count -lt 1) { continue }
            $how = Click-ElementCenter $btns[0]
            $targetHash = $script:HashA
            $wantVal = $want
            $okPoll = Poll-FileCond 12 {
                $im2 = Get-DiskImageByHash $targetHash
                return ($null -ne $im2 -and $null -ne $im2.PSObject.Properties['stars'] -and [double]$im2.stars -eq $wantVal)
            }
            if ($okPoll) { return "try$tryN $how diskStars=$wantVal" }
        }
        return "FAILED star 4.5 click did not persist stars=$want (last disk=$(Get-DiskFieldState $script:HashA 'stars'))"
    }
    $star45How = & $starClick 4.5
    $note += "stars45=$star45How disk=$(Get-DiskFieldState $imgA.hash 'stars')"
    try { Save-FullScreenshot (Shot 'task17-03-stars-45.png') } catch {}
    $gateStars45 = if ($star45How -notlike 'FAILED*') { 'PASS' } else { 'FAIL' }
    Log-Gate 'stars-set-45' $gateStars45 "selected A ($selA1); clicked '$starBtnName' button; $star45How; disk re-read by hash stars=$(Get-DiskFieldState $imgA.hash 'stars') (screenshot task17-03-stars-45.png)"
    $star05How = & $starClick 0.5
    $note += "stars05=$star05How disk=$(Get-DiskFieldState $imgA.hash 'stars')"
    try { Save-FullScreenshot (Shot 'task17-04-stars-05.png') } catch {}
    $gateStars05 = if ($star05How -notlike 'FAILED*') { 'PASS' } else { 'FAIL' }
    Log-Gate 'stars-click-again-05' $gateStars05 "clicked '$starBtnName' again while current=4.5 (click-current-reset rule); $star05How; disk re-read stars=$(Get-DiskFieldState $imgA.hash 'stars') (screenshot task17-04-stars-05.png)"

    # ================= (2) Year: click-fill record, 1999, clear =================
    $yearEl0 = Wait-EditByAria $YearAria 20
    if ($null -eq $yearEl0) { throw "year input not found in details pane" }
    $yearValBefore = Get-EditValue $yearEl0
    $note += "yearValBefore=[$yearValBefore] diskYearA=$(Get-DiskFieldState $imgA.hash 'year')"
    $yc = Element-Center $yearEl0
    Mouse-Click $yc.X $yc.Y
    Start-Sleep -Milliseconds 800
    $yearEl1 = Find-EditByAria $YearAria
    $yearAfterClick = Get-EditValue $yearEl1
    $note += "yearClickFill click=$($yc.X),$($yc.Y) valueAfterClick=[$yearAfterClick]"
    try { Save-FullScreenshot (Shot 'task17-05-year-clickfill.png') } catch {}
    $gateYearFill = if ($yearAfterClick -eq '2000') { 'PASS' } else { 'FAIL' }
    Log-Gate 'year-click-fill-2000' $gateYearFill "clicked empty year input at $($yc.X),$($yc.Y); ValuePattern value after click=[$yearAfterClick] (2000 = click-fill observed; recorded honestly either way) (screenshot task17-05-year-clickfill.png)"
    # Type 1999 (clear first: the click may have filled 2000).
    # Run 5 flake: typed value stayed 2000 (focus/keys lost once);
    # retry clear+type until ValuePattern reads 1999, THEN Enter.
    $yrTypeHow = 'never-verified'
    for ($yrTry = 1; $yrTry -le 4; $yrTry++) {
        $yearEl2 = Find-EditByAria $YearAria
        if ($null -eq $yearEl2) { $yrTypeHow = "try$yrTry year-input-gone"; break }
        $yrTryHow = Clear-And-TypeInto $yearEl2 '1999'
        $yrTypeHow = "try$yrTry $yrTryHow"
        $yrValNow = Get-EditValue (Find-EditByAria $YearAria)
        $yrTypeHow += " verify=[$yrValNow]"
        if ($yrValNow -eq '1999') { break }
        Start-Sleep -Milliseconds 700
    }
    $note += "yearType1999=$yrTypeHow"
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 600
    $hA = "$($imgA.hash)"
    $yrOk = Poll-FileCond 25 {
        $im2 = Get-DiskImageByHash $hA
        return ($null -ne $im2 -and $null -ne $im2.PSObject.Properties['year'] -and [long]$im2.year -eq 1999)
    }
    $note += "year1999DiskOk=$yrOk diskYearA=$(Get-DiskFieldState $hA 'year')"
    try { Save-FullScreenshot (Shot 'task17-06-year-1999.png') } catch {}
    $gateYear1999 = if ($yrOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'year-set-1999' $gateYear1999 "typed 1999 ($yrTypeHow) + Enter; disk re-read by hash year=$(Get-DiskFieldState $hA 'year') pollOk=$yrOk (screenshot task17-06-year-1999.png)"
    # Clear + commit => field absent on disk.
    $yearEl3 = Find-EditByAria $YearAria
    $yrClearFocused = Focus-EditEl $yearEl3
    [System.Windows.Forms.SendKeys]::SendWait('^a')
    Start-Sleep -Milliseconds 200
    [System.Windows.Forms.SendKeys]::SendWait('{DELETE}')
    Start-Sleep -Milliseconds 500
    $yearEl4 = Find-EditByAria $YearAria
    $yrValCleared = Get-EditValue $yearEl4
    $note += "yearClear focus=$yrClearFocused valAfterDelete=[$yrValCleared]"
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 600
    $yrAbsent = Poll-FileCond 25 {
        $im2 = Get-DiskImageByHash $hA
        return ($null -ne $im2 -and $null -eq $im2.PSObject.Properties['year'])
    }
    $note += "yearAbsentDiskOk=$yrAbsent diskYearA=$(Get-DiskFieldState $hA 'year')"
    try { Save-FullScreenshot (Shot 'task17-07-year-cleared.png') } catch {}
    $gateYearAbsent = if ($yrAbsent) { 'PASS' } else { 'FAIL' }
    Log-Gate 'year-clear-absent' $gateYearAbsent "cleared input (valAfterDelete=[$yrValCleared]) + Enter commit; disk re-read year field state=$(Get-DiskFieldState $hA 'year') pollAbsent=$yrAbsent (screenshot task17-07-year-cleared.png)"

    # ================= Setup: showVideoNotes ON via Settings =================
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked (notes setup)" }
    $cbReady = Poll-FileCond 30 { $null -ne (Find-CheckBoxByAria (Get-Root) 'showVideoNotes') }
    $note += "settingsShowVideoNotesReady=$cbReady"
    if (-not $cbReady) { $null = Dump-UIA 'settings-no-showVideoNotes'; throw "showVideoNotes checkbox not found on Settings screen" }
    $svnPre = Get-CheckBoxToggleState (Find-CheckBoxByAria (Get-Root) 'showVideoNotes')
    $svnHow = Toggle-CheckboxToState 'showVideoNotes' $true
    $svnDisk = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'showVideoNotes') -eq $true }
    $note += "showVideoNotesSetup pre=$svnPre how=$svnHow diskOn=$svnDisk"
    try { Save-FullScreenshot (Shot 'task17-08-settings-notes-on.png') } catch {}
    if (-not $svnDisk) { throw "showVideoNotes ON did not persist to settings COPY (setup for notes leg)" }
    $homeBack1 = Return-Home-FromSettings 2
    $note += "returnHomeAfterNotesSetup=$homeBack1"
    $imgANow = Get-DiskImageByHash "$($imgA.hash)"
    $selA2 = Select-ItemByDiskImage $imgANow 'A-notes'
    $note += "selectA-notes=$selA2"

    # ================= (3) Notes: type + blur (disk) =================
    $notesEl0 = Wait-NotesEl 20
    if ($null -eq $notesEl0) { $null = Dump-UIA 'no-notes-textarea'; throw "notes textarea not found after showVideoNotes ON + reselect" }
    $note += "notesElType=$($notesEl0.Current.ControlType.ProgrammaticName) valBefore=[$((Get-EditValue $notesEl0))]"
    # Retry loop (run 8 flake: typed keys lost once, val stayed
    # empty). Clear + type until ValuePattern reads the text.
    $notesTypeHow = 'never-verified'
    for ($nTry = 1; $nTry -le 4; $nTry++) {
        $notesElT = Find-NotesEl
        if ($null -eq $notesElT) { $notesTypeHow = "try$nTry notes-gone"; break }
        $nTryHow = Clear-And-TypeInto $notesElT $NotesText
        $notesTypeHow = "try$nTry $nTryHow"
        $nValNow = Get-EditValue (Find-NotesEl)
        $notesTypeHow += " verify=[$nValNow]"
        if ($nValNow -eq $NotesText) { break }
        Ensure-Foreground
        Start-Sleep -Milliseconds 700
    }
    $note += "notesType=$notesTypeHow"
    # Blur #1: Tab out of the textarea (focus is already there).
    # Run 1 evidence: Tab committed; a rename-input mouse click at
    # stale coords did not (first poll ABSENT, Tab then persisted).
    [System.Windows.Forms.SendKeys]::SendWait('{TAB}')
    Start-Sleep -Milliseconds 800
    $notesOk = Poll-FileCond 20 {
        $im2 = Get-DiskImageByHash $hA
        return ($null -ne $im2 -and "$($im2.notes)" -eq $NotesText)
    }
    $note += "notesDiskOkAfterTab=$notesOk diskNotesA=$(Get-DiskFieldState $hA 'notes')"
    if (-not $notesOk) {
        # Fallback blur path: click the rename input, re-poll.
        $renameElB = Find-EditByAria $RenameAria
        if ($null -ne $renameElB) { $null = Click-ElementCenter $renameElB }
        Start-Sleep -Milliseconds 800
        $notesOk = Poll-FileCond 15 {
            $im2 = Get-DiskImageByHash $hA
            return ($null -ne $im2 -and "$($im2.notes)" -eq $NotesText)
        }
        $note += "notesDiskOkAfterRenameClick=$notesOk diskNotesA=$(Get-DiskFieldState $hA 'notes')"
    }
    try { Save-FullScreenshot (Shot 'task17-09-notes-typed.png') } catch {}
    $gateNotes = if ($notesOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'notes-persist-disk' $gateNotes "typed [$NotesText] ($notesTypeHow), blurred (Tab first, rename-click fallback); disk re-read by hash notes=$(Get-DiskFieldState $hA 'notes') pollOk=$notesOk (screenshot task17-09-notes-typed.png)"

    # ================= (8) Textarea seeding on switch =================
    $imgBNow = Get-DiskImageByHash "$($imgB.hash)"
    $selB1 = Select-ItemByDiskImage $imgBNow 'B-seeding'
    Start-Sleep -Milliseconds 700
    $notesElB = Wait-NotesEl 10
    $notesValB = if ($null -ne $notesElB) { Get-EditValue $notesElB } else { 'NOTFOUND' }
    $diskNotesB = Get-DiskFieldState "$($imgB.hash)" 'notes'
    $note += "seedingB select=$selB1 textareaValB=[$notesValB] diskNotesB=$diskNotesB"
    $imgANow2 = Get-DiskImageByHash "$($imgA.hash)"
    $selA3 = Select-ItemByDiskImage $imgANow2 'A-seeding-back'
    Start-Sleep -Milliseconds 700
    $notesElA2 = Wait-NotesEl 10
    $notesValA2 = if ($null -ne $notesElA2) { Get-EditValue $notesElA2 } else { 'NOTFOUND' }
    $note += "seedingA-back select=$selA3 textareaValA=[$notesValA2]"
    try { Save-FullScreenshot (Shot 'task17-10-notes-seeding.png') } catch {}
    $expectB = ''
    $imBchk = Get-DiskImageByHash "$($imgB.hash)"
    if ($null -ne $imBchk -and $null -ne $imBchk.PSObject.Properties['notes']) { $expectB = "$($imBchk.notes)" }
    $gateSeeding = if (($notesValB -eq $expectB) -and ($notesValA2 -eq $NotesText)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'notes-textarea-seeding' $gateSeeding "switch to B ($selB1): textarea=[$notesValB] expectedFromDisk=[$expectB] (diskNotesB=$diskNotesB); switch back to A ($selA3): textarea=[$notesValA2] expected=[$NotesText] (Task 2 checklist: textarea value seeding on selection switch) (screenshot task17-10-notes-seeding.png)"

    # ================= (4) Rename A -> RenamedMeta (disk) =================
    $imgARen = Get-DiskImageByHash "$($imgA.hash)"
    $oldFileA = "$($imgARen.fileName)"
    $oldPathA = Join-Path $SrcDir $oldFileA
    $oldShaA = (Get-FileHash $oldPathA -Algorithm SHA256).Hash
    $note += "renameBefore oldFileA=$oldFileA oldPathExists=$(Test-Path $oldPathA) oldContentSha=$oldShaA cleanA=[$($imgARen.cleanName)]"
    $renameEl = Wait-EditByAria $RenameAria 15
    if ($null -eq $renameEl) { throw "rename input not found" }
    $renTypeHow = Clear-And-TypeInto $renameEl $NewCleanName
    $note += "renameTypeA=$renTypeHow"
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 800
    $newFileA = "$NewCleanName.mp4"
    $newPathA = Join-Path $SrcDir $newFileA
    $renOk = Poll-FileCond 30 {
        $im2 = Get-DiskImageByHash $hA
        return ($null -ne $im2 -and "$($im2.fileName)" -eq $newFileA -and "$($im2.cleanName)" -eq $NewCleanName)
    }
    $srcOk = (Test-Path $newPathA) -and (-not (Test-Path $oldPathA))
    $newShaA = if (Test-Path $newPathA) { (Get-FileHash $newPathA -Algorithm SHA256).Hash } else { 'missing' }
    $srcListingMid = @(Get-ChildItem $SrcDir -File | ForEach-Object { "$($_.Name)($($_.Length))" })
    $note += "renameAfter pollOk=$renOk srcOk=$srcOk newSha=$newShaA shaUnchanged=$(($newShaA -eq $oldShaA)) srcNow=[$($srcListingMid -join '|')] diskA=$(Get-DiskFieldState $hA 'fileName')"
    try { Save-FullScreenshot (Shot 'task17-11-renamed.png') } catch {}
    $gateRename = if ($renOk -and $srcOk -and ($newShaA -eq $oldShaA)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'rename-success-disk' $gateRename "entered cleanName [$NewCleanName] ($renTypeHow) + Enter; copy hub disk fileName/cleanName pollOk=$renOk (fileName=$(Get-DiskFieldState $hA 'fileName')); temp source: old [$oldFileA] gone=$(-not (Test-Path $oldPathA)) new [$newFileA] present=$(Test-Path $newPathA) contentShaUnchanged=$(($newShaA -eq $oldShaA)) srcNow=[$($srcListingMid -join '|')] (screenshot task17-11-renamed.png)"

    # ---- collision: rename B to the same target ----
    $imgBC = Get-DiskImageByHash "$($imgB.hash)"
    $oldFileB = "$($imgBC.fileName)"
    $oldPathB = Join-Path $SrcDir $oldFileB
    $selB2 = Select-ItemByDiskImage $imgBC 'B-collision'
    $note += "collisionSelect=$selB2 oldFileB=$oldFileB"
    $renameElB2 = Wait-EditByAria $RenameAria 15
    if ($null -eq $renameElB2) { throw "rename input not found for collision leg" }
    $colTypeHow = Clear-And-TypeInto $renameElB2 $NewCleanName
    $note += "collisionType=$colTypeHow"
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 1000
    $errHit = Wait-Text (Get-Root) $ErrExists 30
    if ($null -eq $errHit) { $errHit = Wait-Text (Get-Root) 'errorFileNameExists' 5 }
    if ($null -eq $errHit) { $errHit = Wait-Text (Get-Root) 'rename failed' 5 }
    $note += "collisionErrHit=[$errHit]"
    try { Save-FullScreenshot (Shot 'task17-12-rename-collision.png') } catch {}
    Start-Sleep -Seconds 2
    $imBdisk = Get-DiskImageByHash "$($imgB.hash)"
    $bUnchanged = ($null -ne $imBdisk -and "$($imBdisk.fileName)" -eq $oldFileB)
    $bFileOk = (Test-Path $oldPathB) -and (Test-Path $newPathA)
    $note += "collisionDiskB fileName=$(Get-DiskFieldState "$($imgB.hash)" 'fileName') unchanged=$bUnchanged oldBExists=$(Test-Path $oldPathB) renamedAExists=$(Test-Path $newPathA)"
    # Esc reverts the rename WIP (error note suppressed on focus/Esc).
    $renameElB3 = Find-EditByAria $RenameAria
    if ($null -ne $renameElB3) { $null = Focus-EditEl $renameElB3; [System.Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Milliseconds 600 }
    $gateCollision = if (($null -ne $errHit) -and $bUnchanged -and $bFileOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'rename-collision-error' $gateCollision "renamed B to [$NewCleanName] ($colTypeHow) + Enter; error note visible=[$errHit] (friendly exists-text or bridge status); disk B fileName=$(Get-DiskFieldState "$($imgB.hash)" 'fileName') unchanged=$bUnchanged; temp files: oldB present=$(Test-Path $oldPathB) renamedA present=$(Test-Path $newPathA) (screenshot task17-12-rename-collision.png)"

    # ================= (5) Ctrl+Shift+click tile -> defaultScreen =================
    $imgADS = Get-DiskImageByHash "$($imgA.hash)"
    $titleADS = Get-HubTitle $imgADS
    $selA4 = Select-ItemByDiskImage $imgADS 'A-defaultscreen'
    $note += "dsSelect=$selA4 title=[$titleADS] diskBefore=$(Get-DiskFieldState $hA 'defaultScreen')"
    $tilePt = Get-SelectedTilePoint $titleADS
    if ($null -eq $tilePt) { throw "tile point for defaultScreen leg not found (title [$titleADS])" }
    $note += "dsTilePoint=$($tilePt.X),$($tilePt.Y) via=$($tilePt.Via)"
    try { Save-FullScreenshot (Shot 'task17-13-defaultscreen-before.png') } catch {}
    $dsHow1 = Chord-Mouse-Click $tilePt.X $tilePt.Y
    $dsSet = Poll-FileCond 30 {
        $im2 = Get-DiskImageByHash $hA
        return ($null -ne $im2 -and $null -ne $im2.PSObject.Properties['defaultScreen'])
    }
    $note += "dsChord1 $dsHow1 setPoll=$dsSet disk=$(Get-DiskFieldState $hA 'defaultScreen')"
    try { Save-FullScreenshot (Shot 'task17-14-defaultscreen-set.png') } catch {}
    $gateDefaultSet = if ($dsSet) { 'PASS' } else { 'FAIL' }
    Log-Gate 'defaultscreen-ctrlshift-set' $gateDefaultSet "Ctrl+Shift held (keybd) + mouse click at tile $($tilePt.X),$($tilePt.Y) via=$($tilePt.Via) ($dsHow1); disk re-read defaultScreen=$(Get-DiskFieldState $hA 'defaultScreen') pollSet=$dsSet — modifier delivery WORKED if pollSet (Task 2 checklist item) (screenshots task17-13/14)"
    $tilePt2 = Get-SelectedTilePoint $titleADS
    if ($null -eq $tilePt2) { $tilePt2 = $tilePt }
    $note += "dsTilePoint2=$($tilePt2.X),$($tilePt2.Y) via=$($tilePt2.Via)"
    $dsHow2 = Chord-Mouse-Click $tilePt2.X $tilePt2.Y
    $dsCleared = Poll-FileCond 30 {
        $im2 = Get-DiskImageByHash $hA
        return ($null -ne $im2 -and $null -eq $im2.PSObject.Properties['defaultScreen'])
    }
    $note += "dsChord2 $dsHow2 clearedPoll=$dsCleared disk=$(Get-DiskFieldState $hA 'defaultScreen')"
    try { Save-FullScreenshot (Shot 'task17-15-defaultscreen-cleared.png') } catch {}
    $gateDefaultClear = if ($dsSet -and $dsCleared) { 'PASS' } else { 'FAIL' }
    Log-Gate 'defaultscreen-ctrlshift-clear' $gateDefaultClear "second identical chord at $($tilePt2.X),$($tilePt2.Y) via=$($tilePt2.Via) ($dsHow2); disk re-read defaultScreen=$(Get-DiskFieldState $hA 'defaultScreen') pollCleared=$dsCleared (toggle semantics: same thumb index clears) (screenshot task17-15-defaultscreen-cleared.png)"

    # ================= (6) Thumbnail replace via picker =================
    $imgATh = Get-DiskImageByHash "$($imgA.hash)"
    $selA5 = Select-ItemByDiskImage $imgATh 'A-thumbreplace'
    $note += "thumbSelect=$selA5"
    $thumbPathA = Find-ThumbFile "$($imgA.hash)"
    $thumbPathB = Find-ThumbFile "$($imgB.hash)"
    $thumbBeforeInfo = 'missing'
    if ($thumbPathA -and (Test-Path $thumbPathA)) {
        $tf = Get-Item $thumbPathA
        $thumbBeforeInfo = "path=$thumbPathA size=$($tf.Length) mtime=$($tf.LastWriteTime.ToString('o')) sha=$((Get-FileHash $thumbPathA -Algorithm SHA256).Hash)"
    }
    $note += "thumbBefore $thumbBeforeInfo thumbBPath=$thumbPathB"
    if (-not $thumbPathB -or -not (Test-Path $thumbPathB)) { throw "input JPEG (B thumbnail copy) not found under copy hub asset folder" }
    $titleATh = Get-HubTitle $imgATh
    $tilePtA = Get-SelectedTilePoint $titleATh
    $tileRegion = $null
    if ($null -ne $tilePtA) { $tileRegion = @{ X = $tilePtA.X - 110; Y = $tilePtA.Y - 60; W = 220; H = 120 } }
    $shotThumbBefore = Shot 'task17-16-thumbreplace-before.png'
    try { Save-FullScreenshot $shotThumbBefore } catch {}
    $pickerSteps = @()
    $pickerOkSoFar = $true
    $replaceInvoked = Invoke-ButtonByName (Get-Root) $ReplaceBtn
    $pickerSteps += "replaceButtonInvoke=$replaceInvoked"
    $note += "thumbReplaceInvoke=$replaceInvoked"
    if (-not $replaceInvoked) { $pickerOkSoFar = $false }
    # Wait for a picker dialog window owned by the app process.
    $dlg = $null
    $dlgDetail = ''
    if ($pickerOkSoFar) {
        for ($i = 0; $i -lt 60 -and $null -eq $dlg; $i++) {
            Start-Sleep -Milliseconds 500
            $wins = @(Get-ProcDialogWindows)
            if ($wins.Count -ge 1) {
                $dlg = $wins[0]
                try { $dlgDetail = "class=$($dlg.Current.ClassName) name=[$($dlg.Current.Name)] handle=$($dlg.Current.NativeWindowHandle)" } catch { $dlgDetail = "handle=$($dlg.Current.NativeWindowHandle)" }
            }
        }
    }
    if ($null -eq $dlg) {
        $pickerSteps += "picker-window=NONE after 30s poll"
        $pickerOkSoFar = $false
        $null = Dump-UIA 'thumbreplace-no-picker'
    } else {
        $pickerSteps += "picker-window=$dlgDetail"
        try { [void][Win32T17]::SetForegroundWindow([IntPtr]$dlg.Current.NativeWindowHandle) } catch {}
        Start-Sleep -Milliseconds 600
        # Filename field = bottom-most wide Edit in the dialog
        # (run 3: widest-edit SetFocus failed and typed keys never
        # landed in the field). Raw-click it (Mouse-Click would
        # re-foreground the MAIN window), then ValuePattern-set
        # with readback; fall back to select-all + slow typing.
        # Re-enumerate on a FRESH dialog element ($dlg goes stale;
        # run 4 buttons=0 on the cached element). Filename field =
        # AutomationId 1148 child Edit of the filename ComboBoxEx32
        # (run 4 bottom-most-wide picked a list/search edit whose
        # click selected a folder and typing hit the search box).
        $dlgF = $dlg
        $winsF = @(Get-ProcDialogWindows)
        if ($winsF.Count -ge 1) { $dlgF = $winsF[0] }
        $dlgEdits = @(Get-ElementsByType $dlgF 'ControlType.Edit')
        $pickerSteps += "pickerEdits=$($dlgEdits.Count)"
        # Runs 4-6 evidence: no Edit/ComboBox exposes aid 1148; the
        # filename field is a Pane-ish element in the shell dialog.
        # Dump every dialog element for the record, then locate the
        # field geometrically: widest element right of the
        # filename label in the same Y band.
        $allDlg = @(Get-AllElements $dlgF)
        try {
            $dumpLines = @()
            foreach ($el in $allDlg) {
                try {
                    $r = $el.Current.BoundingRectangle
                    $dumpLines += "$($el.Current.ControlType.ProgrammaticName) | aid=$($el.Current.AutomationId) | name=[$($el.Current.Name)] | class=$($el.Current.ClassName) | rect=($([int]$r.X),$([int]$r.Y),$([int]$r.Width),$([int]$r.Height))"
                } catch {}
            }
            $dumpLines | Set-Content -Path (Join-Path $OutDir 'picker-elements.txt') -Encoding UTF8
        } catch {}
        $fileNameWord = JP @(0x30D5,0x30A1,0x30A4,0x30EB,0x540D)
        $labelEl = $null
        foreach ($el in $allDlg) {
            try { if ($el.Current.Name -and $el.Current.Name.Contains($fileNameWord)) { $labelEl = $el; break } } catch {}
        }
        $fileCombo = $null
        $fileEdit = $null
        if ($null -ne $labelEl) {
            $lr = $labelEl.Current.BoundingRectangle
            $candsF = @()
            foreach ($el in $allDlg) {
                try {
                    $r = $el.Current.BoundingRectangle
                    if ($r.Width -lt 150) { continue }
                    if ($r.X -lt ($lr.X + $lr.Width - 10)) { continue }
                    if ([Math]::Abs($r.Y - $lr.Y) -gt 40) { continue }
                    $candsF += $el
                } catch {}
            }
            if ($candsF.Count -ge 1) { $fileCombo = $candsF | Sort-Object { $_.Current.BoundingRectangle.Width } -Descending | Select-Object -First 1 }
            $pickerSteps += "fileLabelRect=($([int]$lr.X),$([int]$lr.Y),$([int]$lr.Width),$([int]$lr.Height)) fieldCands=$($candsF.Count)"
        } else {
            $pickerSteps += "fileLabel=NOTFOUND"
        }
        $fileEdit = $fileCombo
        if ($null -ne $fileCombo) {
            # Run 7 dump: the child edit is ControlType.Pane with
            # class=Edit aid=1148 (not ControlType.Edit), rect inside
            # the combo. Use it for ValuePattern set/readback.
            $childEdits = @()
            foreach ($el in $allDlg) {
                try {
                    if ($el.Current.ClassName -eq 'Edit' -and "$($el.Current.AutomationId)" -eq '1148') { $childEdits += $el }
                } catch {}
            }
            if ($childEdits.Count -ge 1) { $fileEdit = $childEdits[0] }
            try {
                $fr = $fileCombo.Current.BoundingRectangle
                $pickerSteps += "fileField aid=$($fileCombo.Current.AutomationId) type=$($fileCombo.Current.ControlType.ProgrammaticName) class=$($fileCombo.Current.ClassName) rect=($([int]$fr.X),$([int]$fr.Y),$([int]$fr.Width),$([int]$fr.Height)) childEditPanes=$($childEdits.Count)"
            } catch {}
        }
        $pathLanded = $false
        if ($null -ne $fileEdit) {
            # Click the LEFT part of the field (avoid the dropdown
            # arrow), verifying the dialog actually becomes the
            # foreground window (run 3: keys went to the inactive
            # dialog's owner when foreground was never verified).
            $fieldEl = $fileCombo
            if ($null -eq $fieldEl) { $fieldEl = $fileEdit }
            $fr2 = $fieldEl.Current.BoundingRectangle
            $clickX = [int]($fr2.X + 40)
            $clickY = [int]($fr2.Y + $fr2.Height / 2)
            $fgIsDlg = $false
            for ($fgTry = 1; $fgTry -le 3 -and -not $fgIsDlg; $fgTry++) {
                try { [void][Win32T17]::SetForegroundWindow([IntPtr]$dlg.Current.NativeWindowHandle) } catch {}
                Raw-Mouse-Click $clickX $clickY
                Start-Sleep -Milliseconds 350
                $fgIsDlg = ([Win32T17]::GetForegroundWindow() -eq [IntPtr]$dlg.Current.NativeWindowHandle)
                $pickerSteps += "fgTry$fgTry fgIsDlg=$fgIsDlg"
            }
            $pickerSteps += "fileFieldClick=$clickX,$clickY fgIsDlg=$fgIsDlg"
            Start-Sleep -Milliseconds 400
            $vpOk = $false
            try { $fileEdit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($thumbPathB); $vpOk = $true } catch { $vpOk = $false }
            if (-not $vpOk -and $null -ne $fileCombo -and $fileCombo -ne $fileEdit) {
                try { $fileCombo.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($thumbPathB); $vpOk = $true } catch { $vpOk = $false }
            }
            Start-Sleep -Milliseconds 400
            $valAfterVp = Get-EditValue $fileEdit
            if ($null -eq $valAfterVp -and $null -ne $fileCombo) { $valAfterVp = Get-EditValue $fileCombo }
            $pickerSteps += "valuePatternSet=$vpOk valAfter=[$valAfterVp]"
            if ($valAfterVp -eq $thumbPathB) { $pathLanded = $true } else {
                [System.Windows.Forms.SendKeys]::SendWait('^a')
                Start-Sleep -Milliseconds 200
                [System.Windows.Forms.SendKeys]::SendWait('{DELETE}')
                Start-Sleep -Milliseconds 300
                # Clipboard paste first (per-char SendKeys into a
                # misfocused dialog triggers search-as-you-type);
                # slow typing as fallback. Readback decides.
                $clipOk = $false
                try { [System.Windows.Forms.Clipboard]::SetText($thumbPathB); $clipOk = $true } catch { $clipOk = $false }
                if ($clipOk) {
                    [System.Windows.Forms.SendKeys]::SendWait('^v')
                    Start-Sleep -Milliseconds 500
                    $valAfterPaste = Get-EditValue $fileEdit
                    $pickerSteps += "paste valAfter=[$valAfterPaste]"
                    if ($valAfterPaste -eq $thumbPathB) { $pathLanded = $true }
                } else {
                    $pickerSteps += "clipboardSet=failed"
                }
                if (-not $pathLanded) {
                    [System.Windows.Forms.SendKeys]::SendWait('^a')
                    Start-Sleep -Milliseconds 200
                    [System.Windows.Forms.SendKeys]::SendWait('{DELETE}')
                    Start-Sleep -Milliseconds 300
                    Type-SlowChars $thumbPathB
                    $valAfterType = Get-EditValue $fileEdit
                    $pickerSteps += "typedSlow valAfter=[$valAfterType]"
                    if ($valAfterType -eq $thumbPathB) { $pathLanded = $true }
                }
            }
        } else {
            $pickerSteps += "fileEdit=NONE"
        }
        try { Save-FullScreenshot (Shot 'task17-17-picker-typed.png') } catch {}
        $pickerSteps += "pathLanded=$pathLanded path=$thumbPathB"
        # Confirm via the dialog's own Open button (raw click), else Enter.
        # Fresh dialog element; IDOK AutomationId '1' first, then name.
        $openWord = JP @(0x958B,0x304F)
        $dlgF2 = $dlg
        $winsF2 = @(Get-ProcDialogWindows)
        if ($winsF2.Count -ge 1) { $dlgF2 = $winsF2[0] }
        # Search ALL element types (runs 3-5: ControlType.Button
        # enumeration found 0 Open candidates while the all-elements
        # dump lists the Open button by name).
        # Run 6 evidence: aid '1' also matches shell ListItems
        # (clicked the "ero" folder). Require Button/Pane type +
        # Open name; pick the bottom-most (dialog button row).
        $openBtns = @()
        foreach ($b in (Get-AllElements $dlgF2)) {
            try {
                $bt = $b.Current.ControlType.ProgrammaticName
                if ($bt -ne 'ControlType.Button' -and $bt -ne 'ControlType.Pane') { continue }
                $br = $b.Current.BoundingRectangle
                if ($br.Width -lt 40 -or $br.Width -gt 200 -or $br.Height -lt 15) { continue }
                if ($b.Current.Name -and $b.Current.Name.Contains($openWord)) { $openBtns += $b }
            } catch {}
        }
        if ($openBtns.Count -ge 1) {
            $openBtns = @( $openBtns | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending )
        }
        $pickerSteps += "openCandidates=$($openBtns.Count) names=[$(($openBtns | ForEach-Object { try { "$($_.Current.AutomationId):$($_.Current.Name):$($_.Current.ControlType.ProgrammaticName)" } catch { '?' } }) -join '|')]"
        # Confirm sequence (run 7: raw click on the Open Pane did
        # not confirm): WM_COMMAND IDOK via PostMessage first,
        # then Enter with field focus, then raw click the button.
        $dlgHwndNow = [IntPtr]$dlg.Current.NativeWindowHandle
        $winsNowC = @(Get-ProcDialogWindows)
        if ($winsNowC.Count -ge 1) { $dlgHwndNow = [IntPtr]$winsNowC[0].Current.NativeWindowHandle }
        $pmOk = $false
        try { $pmOk = [Win32T17]::PostMessage($dlgHwndNow, 0x0111, 1, [IntPtr]::Zero) } catch { $pickerSteps += "postIdokErr=$_" }
        $pickerSteps += "postIdok=$pmOk hwnd=$dlgHwndNow"
        $closedPoll = Poll-FileCond 15 { @(Get-ProcDialogWindows).Count -eq 0 }
        $pickerSteps += "pickerClosedAfterIdok=$closedPoll"
        if (-not $closedPoll) {
            # Re-focus the filename field just in case, then Enter.
            try { [void][Win32T17]::SetForegroundWindow($dlgHwndNow) } catch {}
            Start-Sleep -Milliseconds 300
            [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
            $pickerSteps += "sentEnterAfterIdok"
            $closedPoll = Poll-FileCond 10 { @(Get-ProcDialogWindows).Count -eq 0 }
            $pickerSteps += "pickerClosedAfterEnter=$closedPoll"
        }
        if (-not $closedPoll -and $openBtns.Count -ge 1) {
            $oc = Element-Center $openBtns[0]
            Raw-Mouse-Click $oc.X $oc.Y
            $pickerSteps += "openClicked=$($oc.X),$($oc.Y)"
            $closedPoll = Poll-FileCond 10 { @(Get-ProcDialogWindows).Count -eq 0 }
            $pickerSteps += "pickerClosedAfterClick=$closedPoll"
        }
        if (-not $closedPoll) {
            # Record the exact stuck state, then cancel via the
            # dialog's Cancel button (fallback Esc) so the journey
            # can continue honestly past this leg.
            try {
                $winsNow = @(Get-ProcDialogWindows)
                if ($winsNow.Count -ge 1) {
                    $edNames = @((Get-AllElements $winsNow[0]) | ForEach-Object { try { "$($_.Current.Name)" } catch {} } | Where-Object { $_ })
                    $pickerSteps += "pickerStuckElements=[$($edNames -join '|')]"
                    [void][Win32T17]::SetForegroundWindow([IntPtr]$winsNow[0].Current.NativeWindowHandle)
                }
            } catch {}
            try { Save-FullScreenshot (Shot 'task17-18-picker-stuck.png') } catch {}
            $cancelWord = JP @(0x30AD,0x30E3,0x30F3,0x30BB,0x30EB)
            $cancelClicked = $false
            try {
                $winsNow2 = @(Get-ProcDialogWindows)
                if ($winsNow2.Count -ge 1) {
                    $pmCancel = $false
                    try { $pmCancel = [Win32T17]::PostMessage([IntPtr]$winsNow2[0].Current.NativeWindowHandle, 0x0111, 2, [IntPtr]::Zero) } catch { $pmCancel = $false }
                    Start-Sleep -Milliseconds 1200
                    if (@(Get-ProcDialogWindows).Count -eq 0) { $cancelClicked = $true; $pickerSteps += "postIdcancel=$pmCancel closed=true" }
                }
            } catch {}
            try {
                $winsNow2 = @(Get-ProcDialogWindows)
                if (-not $cancelClicked -and $winsNow2.Count -ge 1) {
                    foreach ($b in (Get-AllElements $winsNow2[0])) {
                        try {
                            $bt2 = $b.Current.ControlType.ProgrammaticName
                            if ($bt2 -ne 'ControlType.Button' -and $bt2 -ne 'ControlType.Pane') { continue }
                            $br2 = $b.Current.BoundingRectangle
                            if ($br2.Width -lt 40 -or $br2.Height -lt 15) { continue }
                            if ($b.Current.Name -and $b.Current.Name.Contains($cancelWord)) {
                                $cc = Element-Center $b
                                Raw-Mouse-Click $cc.X $cc.Y
                                $cancelClicked = $true
                                break
                            }
                        } catch {}
                    }
                }
            } catch {}
            if (-not $cancelClicked) {
                [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
                $pickerSteps += "escSentAfterStuck (no cancel button clicked)"
            } else {
                $pickerSteps += "cancelClickedAfterStuck"
            }
            $stillPoll = Poll-FileCond 10 { @(Get-ProcDialogWindows).Count -eq 0 }
            $pickerSteps += "pickerClosedAfterCancel=$stillPoll stillOpen=$(@(Get-ProcDialogWindows).Count -ge 1)"
            $pickerOkSoFar = $false
        }
        # Pane-class field exposes no ValuePattern readback (runs
        # 7-9: valAfter=[] even when the path visibly landed in
        # screenshot task17-17). IDOK closure is the acceptance
        # evidence; the disk thumbnail SHA poll below is the
        # ultimate arbiter (an empty/invalid confirm changes
        # nothing on disk and still fails the gate there).
        if (-not $pathLanded -and -not $closedPoll) { $pickerOkSoFar = $false }
        $pickerSteps += "confirmClosed=$closedPoll pathReadback=$pathLanded (readback-unavailable-on-Pane; visual screenshot task17-17 + IDOK closure + disk SHA poll arbitrate)"
    }
    $note += "pickerSteps=[$($pickerSteps -join '; ')]"
    $thumbChanged = $false
    $thumbAfterInfo = 'unchanged-check-skipped'
    if ($pickerOkSoFar -and $thumbPathA -and (Test-Path $thumbPathA)) {
        $shaBefore = ((($thumbBeforeInfo -split 'sha=')[1]) -split ' ')[0]
        $thumbChanged = Poll-FileCond 90 {
            try {
                $nowSha = (Get-FileHash $thumbPathA -Algorithm SHA256).Hash
                return ($nowSha -ne $shaBefore)
            } catch { return $false }
        }
        $tf2 = Get-Item $thumbPathA
        $thumbAfterInfo = "mtime=$($tf2.LastWriteTime.ToString('o')) sha=$((Get-FileHash $thumbPathA -Algorithm SHA256).Hash) changedPoll=$thumbChanged"
    }
    $note += "thumbAfter $thumbAfterInfo"
    Start-Sleep -Milliseconds 1500
    $shotThumbAfter = Shot 'task17-19-thumbreplace-after.png'
    try { Save-FullScreenshot $shotThumbAfter } catch {}
    $pixDiff = -1.0
    if ($null -ne $tileRegion) {
        try { $pixDiff = Region-DiffPct $shotThumbBefore $shotThumbAfter $tileRegion } catch { $pixDiff = -1.0 }
    }
    $note += "thumbPixDiffPct=$pixDiff region=$($tileRegion | ConvertTo-Json -Compress)"
    $gateThumbReplace = if ($pickerOkSoFar -and $thumbChanged) { 'PASS' } else { 'FAIL' }
    Log-Gate 'thumbnail-replace-picker' $gateThumbReplace "details replace button invoke=$replaceInvoked; picker steps=[$($pickerSteps -join '; ')]; input JPEG (B thumb copy)=$thumbPathB; A thumb before=[$thumbBeforeInfo] after=[$thumbAfterInfo]; tile pixel diff pct=$pixDiff (screenshots task17-16/17/19; FAIL records precisely which picker step failed above)"

    # ================= (7) Meta toggles: bitrate + notes gating =================
    $imgATog = Get-DiskImageByHash "$($imgA.hash)"
    $selA6 = Select-ItemByDiskImage $imgATog 'A-toggles'
    $note += "toggleSelect=$selA6 bitrateDiskBefore=$(Get-SettingToggle $TestSettings 'metaShowBitrate')"
    $bitBase = Test-TextPresent (Get-Root) $BitrateWord
    $note += "bitrateBaseline=[$bitBase]"
    # bitrate: OFF baseline -> Settings ON -> visible -> OFF -> hidden
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked (bitrate ON)" }
    $cbBReady = Poll-FileCond 30 { $null -ne (Find-CheckBoxByAria (Get-Root) 'metaShowBitrate') }
    if (-not $cbBReady) { $null = Dump-UIA 'settings-no-metaShowBitrate'; throw "metaShowBitrate checkbox not found" }
    $bitOnHow = Toggle-CheckboxToState 'metaShowBitrate' $true
    $bitDiskOn = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'metaShowBitrate') -eq $true }
    $note += "bitrateOn how=$bitOnHow diskOn=$bitDiskOn"
    $homeBack2 = Return-Home-FromSettings 2
    $selA7 = Select-ItemByDiskImage (Get-DiskImageByHash "$($imgA.hash)") 'A-bitrate-on'
    Start-Sleep -Milliseconds 700
    $bitOnHit = $null
    for ($i = 0; $i -lt 20 -and $null -eq $bitOnHit; $i++) {
        $bitOnHit = Test-TextPresent (Get-Root) $BitrateWord
        if ($null -eq $bitOnHit) { Start-Sleep -Milliseconds 500 }
    }
    $note += "bitrateOnSelect=$selA7 returnHome=$homeBack2 hit=[$bitOnHit]"
    try { Save-FullScreenshot (Shot 'task17-20-bitrate-on.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked (bitrate OFF)" }
    $bitOffHow = Toggle-CheckboxToState 'metaShowBitrate' $false
    $bitDiskOff = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'metaShowBitrate') -eq $false }
    $note += "bitrateOff how=$bitOffHow diskOff=$bitDiskOff"
    $homeBack3 = Return-Home-FromSettings 2
    $selA8 = Select-ItemByDiskImage (Get-DiskImageByHash "$($imgA.hash)") 'A-bitrate-off'
    Start-Sleep -Milliseconds 700
    $bitOffHit = Test-TextPresent (Get-Root) $BitrateWord
    $note += "bitrateOffSelect=$selA8 returnHome=$homeBack3 hitAfterOff=[$bitOffHit]"
    try { Save-FullScreenshot (Shot 'task17-21-bitrate-off.png') } catch {}
    $gateBitrateToggle = if (($null -eq $bitBase) -and $bitDiskOn -and ($null -ne $bitOnHit) -and $bitDiskOff -and ($null -eq $bitOffHit)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'meta-toggle-bitrate' $gateBitrateToggle "baseline OFF (copy default): bitrate row hit=[$bitBase]; Settings metaShowBitrate ON ($bitOnHow, disk=$bitDiskOn) -> Home select A ($selA7) row hit=[$bitOnHit]; Settings OFF ($bitOffHow, disk=$bitDiskOff) -> Home select A ($selA8) row hit=[$bitOffHit] (screenshots task17-20/21)"
    # showVideoNotes: currently ON -> OFF hidden -> ON visible (+seeding)
    $notesPresentOn = $null -ne (Find-NotesEl)
    $note += "notesTextareaPresentWhileOn=$notesPresentOn"
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked (notes OFF)" }
    $notesOffHow = Toggle-CheckboxToState 'showVideoNotes' $false
    $notesDiskOff = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'showVideoNotes') -eq $false }
    $note += "notesOff how=$notesOffHow diskOff=$notesDiskOff"
    $homeBack4 = Return-Home-FromSettings 2
    $selA9 = Select-ItemByDiskImage (Get-DiskImageByHash "$($imgA.hash)") 'A-notes-off'
    Start-Sleep -Milliseconds 700
    $notesElOff = Find-NotesEl
    $note += "notesOffSelect=$selA9 returnHome=$homeBack4 textareaAfterOffPresent=$($null -ne $notesElOff)"
    try { Save-FullScreenshot (Shot 'task17-22-notes-off.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked (notes ON again)" }
    $notesOnHow = Toggle-CheckboxToState 'showVideoNotes' $true
    $notesDiskOn = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'showVideoNotes') -eq $true }
    $note += "notesOnAgain how=$notesOnHow diskOn=$notesDiskOn"
    $homeBack5 = Return-Home-FromSettings 2
    $selA10 = Select-ItemByDiskImage (Get-DiskImageByHash "$($imgA.hash)") 'A-notes-on-again'
    Start-Sleep -Milliseconds 700
    $notesElOn2 = Wait-NotesEl 10
    $notesValOn2 = if ($null -ne $notesElOn2) { Get-EditValue $notesElOn2 } else { 'NOTFOUND' }
    $note += "notesOnAgainSelect=$selA10 returnHome=$homeBack5 textareaVal=[$notesValOn2] expected=[$NotesText]"
    try { Save-FullScreenshot (Shot 'task17-23-notes-on-again.png') } catch {}
    $gateNotesToggle = if ($notesPresentOn -and $notesDiskOff -and ($null -eq $notesElOff) -and $notesDiskOn -and ($null -ne $notesElOn2) -and ($notesValOn2 -eq $NotesText)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'meta-toggle-notes' $gateNotesToggle "showVideoNotes ON (from setup): textarea present=$notesPresentOn; Settings OFF ($notesOffHow, disk=$notesDiskOff) -> Home select A ($selA9) textarea present=$($null -ne $notesElOff) (required absent); Settings ON again ($notesOnHow, disk=$notesDiskOn) -> Home select A ($selA10) textarea value=[$notesValOn2] expected=[$NotesText] (screenshots task17-22/23)"

    # ================= Clean close =================
    [void](Clean-Close 'launch1')
    $proc = $null
    $hubFinal = (Read-JsonRetry $HubPath 15).Json
    $note += "afterCloseDiskImages=$(if ($null -ne $hubFinal) { @($hubFinal.images).Count } else { 'unreadable' }) finalA=$(Get-DiskFieldState $hA 'fileName') stars=$(Get-DiskFieldState $hA 'stars') notes=$(Get-DiskFieldState $hA 'notes')"
    Log-Step 'clean-close' 'PASS' "clean X exit after all legs"

    $allGates = @($gateInputDirs,$gateStars45,$gateStars05,$gateYearFill,$gateYear1999,$gateYearAbsent,$gateNotes,$gateSeeding,$gateRename,$gateCollision,$gateDefaultSet,$gateDefaultClear,$gateThumbReplace,$gateBitrateToggle,$gateNotesToggle)
    $corePass = ($allGates -notcontains 'FAIL') -and ($allGates -notcontains 'FAIL-DEAD')
    $pass = $corePass
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task17-99-failure.png') }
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
    journey = 'task17-metadata'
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
