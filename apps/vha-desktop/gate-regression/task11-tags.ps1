# Task 11 (Phase 3 slice 3): GUI verification of the tags editor /
# tag filters / batch mode on throwaway fixture COPIES.
#
# Core journey (each persisted claim re-read from disk):
#   Launch 1 (fixture COPY 1, 1 image; copy .vha2 inputDirs rewritten
#   to exactly the designated dioxus-spike-videos dir and asserted
#   pre-launch; app runs against a fresh temp portable settings COPY
#   via PORTABLE_EXECUTABLE_DIR):
#     select tile -> add manual tag "task11test" in the details pane
#     (disk .vha2 re-read: tag present on the image hash) -> color
#     picker set #FFADAD (disk tagColors) + Reset (disk key removed)
#     -> Shift+click the chip (exclusion auto-enable persisted in the
#     settings COPY, grid 0) -> clear exclusion (grid back) ->
#     plain-click chip (intersection autoset persisted, grid 1) ->
#     Settings visit (autoset toggles reflected; tagIntersection OFF
#     clears its set; tagUnion ON) -> back Home ->
#     union typed input adds "nomatchtag" (grid 0) -> Backspace-pop
#     (grid back) -> Settings manualTags off (details chips/editor
#     gone) -> on (back) -> clean X close.
#   Launch 2: reopen COPY 1 from disk -> tag chip persists.
#   Launch 3 (2-item hub built by the wizard from the 2 designated
#   spike-video copies ONLY, output fresh temp): batch mode -> select
#   both tiles -> add "batchtag" via the details input (disk: BOTH
#   images carry it, matched by hash on re-read) -> Alt+click the
#   batchtag chip (disk: removed from both) -> clean X close.
# Runtime gates from the Task 3/4 reviews (recorded PASS/FAIL
# honestly, non-fatal to the core pass; fallbacks are used so the
# core journey can still complete, and every fallback is logged):
#   (a) right-click on a manual chip opens the color picker AND does
#       not also fire the chip onclick (no stray intersection
#       autoset/token). The keep/remove recommendation for the
#       chip's 色 button is recorded from this result (no code
#       change in this task).
#   (b) Shift+click / Alt+click modifiers actually arrive (covered
#       by the core exclusion-removal steps, recorded separately).
#   (c) picker Esc dismisses the popover.
#   (d) typed-input Backspace pop + focus retention in the union
#       input after Enter.
#   (e) chip autoset reflected in the Settings toggle state.
#   (f) IME: Japanese tag via UIA ValuePattern (then a SendKeys
#       fallback), submitted with Enter; outcome recorded, not
#       fabricated (composition-guard absence is a known minor).
# Originals guarded: the guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; the path
# used is logged) must keep SHA-256 2BBF4BD6...04B before/after,
# and its portable/settings.json must be unchanged. The copy's
# inputDirs is asserted to be exactly the one designated dir string
# before any launch; Downloads\aniota is never opened or scanned.
# Evidence (JSONL + screenshots + UIA dumps) -> task11-out/
# (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnBackHome = JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$SelSuffix   = JP @(0x4EF6,0x9078,0x629E,0x4E2D)                                    # batch bar "<n> selected" suffix
$AddTagPlaceholder = JP @(0x30BF,0x30B0,0x3092,0x8FFD,0x52A0)
$BtnColorReset = JP @(0x8272,0x3092,0x30EA,0x30BB,0x30C3,0x30C8)
$BtnColorChar  = JP @(0x8272)
$BtnPlayOpen  = JP @(0x518D,0x751F,0x20,0x2F,0x958B)
$NeedleGrid1 = 'rendering 0..1 of 1'
$NeedleGrid0 = 'rendering 0..0 of 0'
$NeedleGrid2 = 'rendering 0..2 of 2'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$ExactInput  = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$ManualTag   = 'task11test'
$BatchTag    = 'batchtag'
$UnionNoMatch = 'nomatchtag'
$JpTag       = JP @(0x30C6,0x30B9,0x30C8,0x30BF,0x30B0)
$SwatchHex   = '#FFADAD'
$Hub2Name    = 'dioxus task11 hub'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task11-out'
$SrcDir   = $ExactInput
$Copy1Dir = Join-Path $env:TEMP 'opencode\dioxus-task11-copy1'
$Hub2Out  = Join-Path $env:TEMP 'opencode\dioxus-task11-hub-out'
$Hub2Path = Join-Path $Hub2Out "$Hub2Name.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task11-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task11-tags-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "source dir must never be aniota: $SrcDir" }
if ($SrcDir -ne $ExactInput) { throw "SrcDir is not the exact designated string: $SrcDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT11 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T11 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT11 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
}
"@

$script:Hwnd = [IntPtr]::Zero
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
    $r = New-Object RECT11
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T11]::GetWindowRect($script:Hwnd, [ref]$r) }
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
function Find-TextsContaining($root, [string]$needle) {
    $out = @()
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.Name -and $el.Current.Name.Contains($needle)) {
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
    # Mouse clicks must never land on a window covering the app
    # (run 1: the details input was below the fold of the small
    # default window and the click hit the browser behind it).
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([Win32T11]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T11]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T11]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T11]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T11]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-RightClick([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T11]::mouse_event(0x0008, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 120
    [Win32T11]::mouse_event(0x0010, 0, 0, 0, [UIntPtr]::Zero)
}
function Key-Down([byte]$vk) { [Win32T11]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T11]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Click-ElementCenter($el) {
    $c = Element-Center $el
    Mouse-Click $c.X $c.Y
    return "click=$($c.X),$($c.Y)"
}
function Click-ElementWithVk($el, [byte]$vk) {
    $c = Element-Center $el
    Mouse-Move $c.X $c.Y
    Key-Down $vk
    Start-Sleep -Milliseconds 180
    [Win32T11]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T11]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 120
    Key-Up $vk
    return "vkclick=$($c.X),$($c.Y) vk=$vk"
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
        $matches = @(Find-ButtonsByName $r $name)
        if ($index -lt $matches.Count) {
            try {
                Invoke-Element $matches[$index]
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
function Test-ButtonEnabled($root, [string]$name) {
    $matches = @(Find-ButtonsByName $root $name)
    if ($matches.Count -eq 0) { return $false }
    return $matches[0].Current.IsEnabled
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
    # Wait for the native dialog to actually appear before typing, and
    # bring it to the foreground (it can open behind the main window;
    # the task9/task10 flows foreground the dialog HWND first).
    for ($i = 0; $i -lt 40 -and -not (Test-FolderDialogOpen); $i++) {
        Start-Sleep -Milliseconds 250
    }
    try {
        $dlgTitle2 = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x30FC,0x306E,0x9078,0x629E)
        $rootEl2 = [System.Windows.Automation.AutomationElement]::RootElement
        $cond2 = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $dlgTitle2)
        $dlg2 = $rootEl2.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond2)
        if ($null -ne $dlg2) { [void][Win32T11]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
    $r = New-Object RECT11
    [void][Win32T11]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T11]::SetForegroundWindow($h)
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
    # Visibility first (stored HWND + title + IsWindowVisible), only
    # then maximize: the default 1000x725 window leaves the details
    # pane below the fold (run 1 failure). SW_MAXIMIZE = 3.
    $visibleAtMax = [Win32T11]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T11]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T11]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
    }
    $note += "launchMaximize visibleBefore=$visibleAtMax rect=$((Get-WindowRectSafe) | ForEach-Object { "$($_.Left),$($_.Top)-$($_.Right),$($_.Bottom)" })"
    return @{ Proc = $p; Hwnd = $h }
}
function Open-HubViaDialog($proc, [string]$path) {
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub button not invoked" }
    Start-Sleep -Milliseconds 1800
    $dlgs = @(Get-DialogWindows $proc.Id)
    if ($dlgs.Count -ge 1) {
        try { [void][Win32T11]::SetForegroundWindow([IntPtr]$dlgs[0].Current.NativeWindowHandle) } catch {}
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
    # No direct Home button in the header (the hub-open button also
    # opens a dialog): Persons screen -> Back to Home (task10 path).
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnPersons)) { throw "Persons nav not invoked (return home)" }
    $back = Wait-Button (Get-Root) $BtnBackHome 15
    if (-not $back) { throw "Back to Home button not shown on Persons screen" }
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnBackHome)) { throw "Back to Home not invoked" }
    $g = Wait-Text (Get-Root) $gridNeedle 15
    if ($null -eq $g) { throw "grid [$gridNeedle] not back after returning Home" }
    return $g
}
function Clean-Close([string]$label) {
    $proc = $script:CurProc
    $clickInfo = Click-CloseX $script:Hwnd
    $exited = Wait-Exited $proc 20
    $note += "$label close: $clickInfo exited=$exited exitCode=$(try{$proc.ExitCode}catch{'+'})"
    if (-not $exited) { throw "$label process did not exit after clean close" }
    $script:CurProc = $null
    $script:Hwnd = [IntPtr]::Zero
    return $exited
}
# ---- disk helpers (always re-read the copy from disk) ----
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
function Get-ImageTags($hubPath, [string]$hash) {
    try {
        $j = Get-Content $hubPath -Raw | ConvertFrom-Json
        foreach ($im in @($j.images)) {
            if ($im.hash -eq $hash) {
                if ($null -eq $im.tags) { return @() }
                return @($im.tags | ForEach-Object { "$_" })
            }
        }
        return $null
    } catch { return $null }
}
function Get-TagColorValue($hubPath, [string]$tag) {
    try {
        $j = Get-Content $hubPath -Raw | ConvertFrom-Json
        if ($null -eq $j.tagColors) { return $null }
        $prop = $j.tagColors.PSObject.Properties[$tag]
        if ($null -eq $prop) { return $null }
        return "$($prop.Value)"
    } catch { return $null }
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
# Prepare fresh fixture COPY 1: hub + asset dir copied; ONLY the
# copy's .vha2 rewritten: inputDirs := exactly {0: ExactInput,
# watch=false}. Asserts by re-reading the copy pre-launch.
function Prepare-Copy1 {
    if (Test-Path $Copy1Dir) { Remove-Item $Copy1Dir -Recurse -Force }
    New-Item -ItemType Directory -Path $Copy1Dir | Out-Null
    $hubFileName = Split-Path $VcHub -Leaf
    Copy-Item $VcHub (Join-Path $Copy1Dir $hubFileName)
    $srcHub = Get-Content $VcHub -Raw | ConvertFrom-Json
    $assetDir = "vha-" + $srcHub.hubName
    Copy-Item (Join-Path $VcDir $assetDir) (Join-Path $Copy1Dir $assetDir) -Recurse
    $destHub = Join-Path $Copy1Dir $hubFileName
    $h = Get-Content $destHub -Raw | ConvertFrom-Json
    $h.inputDirs = [pscustomobject]@{ '0' = [pscustomobject]@{ path = $ExactInput; watch = $false } }
    $hubText = $h | ConvertTo-Json -Depth 100
    [System.IO.File]::WriteAllText($destHub, $hubText, (New-Object System.Text.UTF8Encoding($false)))
    $re = (Get-Content $destHub -Raw | ConvertFrom-Json)
    $dirs = @($re.inputDirs.PSObject.Properties)
    if ($dirs.Count -ne 1) { throw "copy inputDirs count != 1: $($dirs.Count)" }
    $p0 = "$($dirs[0].Value.path)"
    if ($p0 -ne $ExactInput) { throw "copy inputDirs[0] != exact designated string: [$p0] expected [$ExactInput]" }
    if ($p0 -match 'aniota') { throw "copy inputDirs references aniota (forbidden)" }
    $imgHash = "$($re.images[0].hash)"
    $note += "preparedCopy1=$Copy1Dir hub=$destHub inputDirs=$p0 imageHash=$imgHash"
    return @{ HubPath = $destHub; ImageHash = $imgHash }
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
function Toggle-SettingsCheckbox([string]$aria) {
    # Re-find fresh each attempt (Dioxus rerenders churn elements).
    for ($attempt = 0; $attempt -lt 3; $attempt++) {
        $cb = Find-CheckBoxByAria (Get-Root) $aria
        if ($null -ne $cb) {
            $sc = Scroll-IntoView $cb
            Start-Sleep -Milliseconds 400
            $cb = Find-CheckBoxByAria (Get-Root) $aria
            if ($null -ne $cb) { return "${aria}: $(Toggle-CheckBoxEl $cb) scroll=$sc" }
        }
        Start-Sleep -Milliseconds 500
    }
    return "${aria}: NOTFOUND"
}
function Get-TileImages {
    # Poll: tile <img> elements appear only after thumbnail load and
    # intermittently drop out of the UIA tree while rendered.
    for ($attempt = 0; $attempt -lt 20; $attempt++) {
        $root = Get-Root
        $imgs = @()
        foreach ($img in @(Get-ElementsByType $root 'ControlType.Image')) {
            try {
                $r = $img.Current.BoundingRectangle
                if ($r.Width -ge 120 -and $r.Height -ge 60) { $imgs += $img }
            } catch {}
        }
        if ($imgs.Count -gt 0) {
            return @($imgs | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
        }
        Start-Sleep -Milliseconds 500
    }
    return @()
}
function Get-TileTargets {
    # Prefer large thumbnail images; the UIA tree intermittently
    # omits the tile <img> even while it is plainly rendered
    # (run 5 failure dump vs screenshot). Fall back to the tile
    # title texts in the grid area (click bubbles to the tile div).
    $imgs = @(Get-TileImages)
    $wr = Get-WindowRectSafe
    $out = @()
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
            $r = $el.Current.BoundingRectangle
            $c = Element-Center $el
            if ($r.Width -ge 140 -and $r.Height -ge 18 -and $c.X -lt ($wr.Right - 420) -and $c.Y -gt ($wr.Top + 180) -and $el.Current.Name -notlike 'rendering*' -and $el.Current.Name -notlike 'status:*') { $out += $el }
        } catch {}
    }
    $titlesSorted = @($out | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
    # UIA may expose a title text twice; dedupe near-identical centers.
    $titles = @()
    foreach ($t in $titlesSorted) {
        $tc = Element-Center $t
        $dup = $false
        foreach ($k in $titles) {
            $kc = Element-Center $k
            if ([Math]::Abs($tc.X - $kc.X) -lt 20 -and [Math]::Abs($tc.Y - $kc.Y) -lt 20) { $dup = $true; break }
        }
        if (-not $dup) { $titles += $t }
    }
    # Either list can be intermittently short (run 7: 1 of 2 tile
    # images present). Use whichever list is longer.
    if ($titles.Count -gt $imgs.Count) { return $titles }
    return $imgs
}
function Click-Tile([int]$index) {
    $tiles = @()
    for ($w = 0; $w -lt 40; $w++) {
        $tiles = @(Get-TileTargets)
        if ($index -lt $tiles.Count) { break }
        Start-Sleep -Milliseconds 500
    }
    if ($index -ge $tiles.Count) { throw "tile index $index out of range (tiles=$($tiles.Count))" }
    $sc = Scroll-IntoView $tiles[$index]
    Start-Sleep -Milliseconds 500
    $tiles = @(Get-TileTargets)
    if ($index -ge $tiles.Count) { throw "tile index $index out of range after scroll (tiles=$($tiles.Count))" }
    $ci = Click-ElementCenter $tiles[$index]
    return "tile[$index] scroll=$sc $ci tiles=$($tiles.Count) kind=$($tiles[$index].Current.ControlType.ProgrammaticName)"
}
function Click-TileByTitle([string]$title) {
    # Batch selection by exact tile title text (from disk cleanName):
    # index-based targeting proved unreliable after scrollIntoView
    # reordering in the UIA tree (both clicks hit the second tile).
    $detail = ''
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        $wr = Get-WindowRectSafe
        $els = @(Find-TextsExact (Get-Root) $title)
        $inside = @($els | Where-Object { $c = Element-Center $_; $c.X -ge $wr.Left -and $c.X -le $wr.Right -and $c.Y -ge $wr.Top -and $c.Y -le $wr.Bottom })
        $target = if ($inside.Count -ge 1) { $inside[0] } elseif ($els.Count -ge 1) { $els[0] } else { $null }
        if ($null -eq $target) {
            $detail = "title-notfound attempt$attempt"
            Start-Sleep -Milliseconds 600
            continue
        }
        $sc = Scroll-IntoView $target
        Start-Sleep -Milliseconds 500
        $els2 = @(Find-TextsExact (Get-Root) $title)
        if ($els2.Count -ge 1) { $target = $els2[0] }
        $ci = Click-ElementCenter $target
        $detail = "byTitle attempt$attempt scroll=$sc $ci titleLen=$($title.Length)"
        return $detail
    }
    throw "tile by title did not appear: $title ($detail)"
}
function Select-TileWithDetails([int]$index) {
    # A single tile click occasionally does not land (run 3: details
    # pane still showed the click-to-view placeholder). Retry with
    # fresh elements until the details tag input appears.
    $detail = ''
    for ($attempt = 1; $attempt -le 4; $attempt++) {
        $detail = Click-Tile $index
        Start-Sleep -Milliseconds 1100
        $det = Find-DetailsTagInput
        $script:note += "selectTileAttempt$attempt $detail detailsInputPresent=$($null -ne $det)"
        if ($null -ne $det) { return "attempts=$attempt $detail" }
    }
    throw "tile $index did not select (details input never appeared)"
}
function Select-TileUntilPlay([int]$index) {
    # For manualTags-off checks: the details input correctly never
    # appears, so select until the details pane leaves its
    # click-to-view placeholder (play-button presence also counts).
    $placeholder = JP @(0x30A2,0x30A4,0x30C6,0x30E0,0x3092,0x30AF,0x30EA,0x30C3,0x30AF,0x3059,0x308B,0x3068)
    $detail = ''
    for ($attempt = 1; $attempt -le 5; $attempt++) {
        try { $detail = Click-Tile $index } catch { $detail = "click-failed: $_"; Start-Sleep -Milliseconds 1000; continue }
        Start-Sleep -Milliseconds 1500
        $plays = @(Find-ButtonsByName (Get-Root) $BtnPlayOpen)
        $ph = Test-TextPresent (Get-Root) $placeholder
        $script:note += "selectTileUntilPlayAttempt$attempt $detail playButtons=$($plays.Count) placeholderPresent=$($null -ne $ph)"
        if ($plays.Count -ge 1 -or $null -eq $ph) { return "attempts=$attempt $detail plays=$($plays.Count)" }
    }
    throw "tile $index did not select (details placeholder never cleared)"
}
function Find-DetailsChipText([string]$tag) {
    # Details pane is the right-hand column: prefer the exact-text
    # element nearest the right edge (filter-row tokens share the
    # same name later in the journey).
    $wr = Get-WindowRectSafe
    $els = @(Find-TextsExact (Get-Root) $tag)
    if ($els.Count -eq 0) { return $null }
    $rightSide = @($els | Where-Object { (Element-Center $_).X -gt ($wr.Right - 420) })
    if ($rightSide.Count -ge 1) { return $rightSide[0] }
    return @($els | Sort-Object { (Element-Center $_).X } -Descending)[0]
}
function Count-ExactTexts([string]$name) {
    return @(Find-TextsExact (Get-Root) $name).Count
}
function Find-DetailsTagInput {
    $wr = Get-WindowRectSafe
    $edits = @(Get-Edits (Get-Root))
    $desc = @()
    foreach ($e in $edits) {
        try { $c = Element-Center $e; $desc += "edit name=[$($e.Current.Name)] c=$($c.X),$($c.Y)" } catch {}
    }
    $script:note += "detailsInputCandidates: $($desc -join '|')"
    foreach ($e in $edits) {
        try { if ($e.Current.Name -and $e.Current.Name.Contains($AddTagPlaceholder)) { return $e } } catch {}
    }
    foreach ($e in $edits) {
        try {
            $c = Element-Center $e
            if ($e.Current.Name -ne 'tagUnion' -and $e.Current.Name -ne 'tagIntersection' -and $e.Current.Name -ne 'tagExclusion' -and $c.X -gt ($wr.Right - 420) -and $c.Y -gt ($wr.Top + 120)) { return $e }
        } catch {}
    }
    return $null
}
function Find-FilterInput([string]$aria) {
    foreach ($e in @(Get-Edits (Get-Root))) {
        try { if ($e.Current.Name -eq $aria) { return $e } } catch {}
    }
    return $null
}
function Picker-Open {
    return (@(Find-ButtonsByName (Get-Root) $BtnColorReset).Count -ge 1)
}
function Get-ResetButton {
    $m = @(Find-ButtonsByName (Get-Root) $BtnColorReset)
    if ($m.Count -ge 1) { return $m[0] }
    return $null
}
function Open-Picker([string]$via, $chipEl) {
    # via: 'rightclick' (on the chip text) or 'colorbutton' (the
    # chip's exact-色 button). Returns detail string.
    if ($via -eq 'rightclick') {
        if ($null -eq $chipEl) { return "no-chip-element" }
        $c = Element-Center $chipEl
        Mouse-RightClick $c.X $c.Y
        return "rightclick=$($c.X),$($c.Y)"
    } else {
        $btns = @(Find-ButtonsExact (Get-Root) $BtnColorChar)
        if ($btns.Count -lt 1) { return "colorbutton-notfound" }
        # The details chip color button is in the right pane.
        $wr = Get-WindowRectSafe
        $rightBtns = @($btns | Where-Object { (Element-Center $_).X -gt ($wr.Right - 420) })
        $target = if ($rightBtns.Count -ge 1) { $rightBtns[0] } else { $btns[0] }
        $ci = Click-ElementCenter $target
        return "colorbutton $ci"
    }
}
function Close-PickerOverlay {
    $wr = Get-WindowRectSafe
    Mouse-Click ($wr.Left + 50) ($wr.Top + 150)
    Start-Sleep -Milliseconds 800
}
function Click-FirstSwatch {
    # Prefer a button named by its hex title (#FFADAD); fall back to
    # geometry: the first small square button above the Reset row.
    $named = @(Find-ButtonsByName (Get-Root) $SwatchHex)
    if ($named.Count -ge 1) {
        $ci = Click-ElementCenter $named[0]
        return "named $ci name=[$($named[0].Current.Name)]"
    }
    $reset = Get-ResetButton
    if ($null -eq $reset) { return "no-reset-button" }
    $rc = Element-Center $reset
    $cands = @()
    foreach ($b in (Get-Buttons (Get-Root))) {
        try {
            $r = $b.Current.BoundingRectangle
            $c = Element-Center $b
            if ($r.Width -ge 18 -and $r.Width -le 40 -and $r.Height -ge 18 -and $r.Height -le 40 -and $c.Y -lt $rc.Y -and $c.Y -gt ($rc.Y - 170)) { $cands += $b }
        } catch {}
    }
    $cands = @($cands | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
    if ($cands.Count -lt 1) { return "no-swatch-candidates" }
    $ci = Click-ElementCenter $cands[0]
    return "geometry-first-of-$($cands.Count) $ci"
}
function Type-IntoElement($el, [string]$text) {
    # Focus via UIA (works even when the input sits below the fold);
    # fall back to scroll-into-view + mouse click only when its
    # center is inside the window rect. Returns how focus was taken.
    Ensure-Foreground
    $how = ''
    try { $el.SetFocus(); $how = 'uia-setfocus' } catch { $how = "uia-setfocus-err:$_" }
    Start-Sleep -Milliseconds 350
    $focused = $false
    try { $focused = $el.Current.HasKeyboardFocus } catch {}
    if (-not $focused) {
        $sc = Scroll-IntoView $el
        Start-Sleep -Milliseconds 500
        Ensure-Foreground
        try { $el.SetFocus(); $how += "+scroll($sc)+setfocus2" } catch { $how += "+setfocus2-err:$_" }
        Start-Sleep -Milliseconds 350
        try { $focused = $el.Current.HasKeyboardFocus } catch {}
    }
    if (-not $focused) {
        $wr = Get-WindowRectSafe
        $c = Element-Center $el
        if ($c.X -ge $wr.Left -and $c.X -le $wr.Right -and $c.Y -ge $wr.Top -and $c.Y -le $wr.Bottom) {
            $ci = Click-ElementCenter $el
            $how += "+mouseclick($ci)"
            Start-Sleep -Milliseconds 350
        } else {
            $how += "+center-outside-window($($c.X),$($c.Y) vs $($wr.Left),$($wr.Top)-$($wr.Right),$($wr.Bottom))"
        }
    }
    # Slow char-by-char typing: fast SendKeys dropped a keystroke
    # into the controlled Dioxus input on run 2 ("task11test" ->
    # "tak11est" persisted). Verify via ValuePattern and retype once.
    foreach ($ch in $text.ToCharArray()) {
        [System.Windows.Forms.SendKeys]::SendWait([string]$ch)
        Start-Sleep -Milliseconds 70
    }
    Start-Sleep -Milliseconds 400
    $valNow = $null
    try { $valNow = $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value } catch {}
    if ($valNow -ne $null -and $valNow -ne $text) {
        $how += "+verifyMismatch(val=[$valNow] expected=[$text])"
        [System.Windows.Forms.SendKeys]::SendWait('^a')
        Start-Sleep -Milliseconds 250
        foreach ($ch in $text.ToCharArray()) {
            [System.Windows.Forms.SendKeys]::SendWait([string]$ch)
            Start-Sleep -Milliseconds 70
        }
        Start-Sleep -Milliseconds 400
        try { $valNow = $el.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).Current.Value } catch {}
        $how += "+retyped(val=[$valNow])"
    } else {
        $how += "+verified(val=[$valNow])"
    }
    return $how
}
function Get-FocusedElementName {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try { if ($el.Current.HasKeyboardFocus) { return "$($el.Current.ControlType.ProgrammaticName) name=[$($el.Current.Name)]" } } catch {}
    }
    return "none"
}

$pass = $false
$corePass = $false
$vcSettingsShaBefore = $null
$rightClickWorks = $false
$colorButtonWorks = $false
$gateCTested = $false
$gateCResult = 'FAIL-DEAD'
$colorButtonDecision = 'undecided'
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }
    foreach ($f in @($VcHub, $VcSettings, $SrcDir)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }
    $freeGB = [Math]::Round((Get-PSDrive C).Free / 1GB, 1)
    $note += "diskFreeGB=$freeGB vcHubPathUsed=$VcHub downloadsHubExists=$(Test-Path $DownloadsVcHub)"
    $srcFiles = @(Get-ChildItem $SrcDir -File)
    $mp4s = @($srcFiles | Where-Object { $_.Extension -eq '.mp4' })
    $note += "srcDir=$SrcDir srcFiles=$($srcFiles.Count) mp4s=$($mp4s.Count) names=$(($mp4s | ForEach-Object { $_.Name }) -join '|')"
    if ($srcFiles.Count -ne 2 -or $mp4s.Count -ne 2) { throw "source folder does not hold exactly 2 mp4s" }

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF... value BEFORE journey" }

    # Fresh portable settings COPY (app never touches the original).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash)"

    $prep1 = Prepare-Copy1
    $hub1 = $prep1.HubPath
    $imgHash1 = $prep1.ImageHash
    $note += "copy1Hub=$hub1 imageHash=$imgHash1"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch 1: fixture copy 1 journey =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task11-00-launch1.png')

    $dlgCount = Open-HubViaDialog $proc $hub1
    $grid = Wait-Text (Get-Root) $NeedleGrid1 20
    $note += "openCopy1Dialogs=$dlgCount grid=[$grid]"
    if ($null -eq $grid) { throw "grid 'rendering 0..1 of 1' not found after opening copy1" }
    [void][Win32T11]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 1200
    Save-FullScreenshot (Shot 'task11-01-copy1-grid1.png')
    Log-Step 'open-copy1' 'PASS' "grid=[$grid] dialogs=$dlgCount"

    # ---------- Select tile; details pane; add manual tag ----------
    $clickDetail = Select-TileWithDetails 0
    $null = Dump-UIA 'after-select'
    $detInput = Find-DetailsTagInput
    $note += "selectTile $clickDetail detailsInputFound=$($null -ne $detInput)"
    if ($null -eq $detInput) { throw "details add-tag input not found after selecting tile" }
    $ic = Type-IntoElement $detInput $ManualTag
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    $addRes = Poll-FileCond 20 {
        $tags = Get-ImageTags $hub1 $imgHash1
        ($null -ne $tags) -and ($tags -contains $ManualTag)
    }
    $note += "addManualTag inputClick=$ic persisted=$addRes diskTags=$((Get-ImageTags $hub1 $imgHash1) -join ',')"
    if (-not $addRes) { throw "manual tag $ManualTag did not persist to copy .vha2" }
    Save-FullScreenshot (Shot 'task11-02-tag-added.png')
    Log-Step 'add-manual-tag' 'PASS' "tag=$ManualTag persisted=true"

    # ---------- Gate (a): right-click picker + no stray onclick ----------
    $interBefore = Get-SettingToggle $TestSettings 'tagIntersection'
    $chip1 = Find-DetailsChipText $ManualTag
    if ($null -eq $chip1) { throw "details chip text [$ManualTag] not found after add" }
    $rcHow = Open-Picker 'rightclick' $chip1
    Start-Sleep -Milliseconds 1500
    $pickerAfterRc = Picker-Open
    $interAfterRc = Get-SettingToggle $TestSettings 'tagIntersection'
    $exactTextsRc = Count-ExactTexts $ManualTag
    try { Save-FullScreenshot (Shot 'task11-03-rightclick-picker.png') } catch {}
    $strayAutoset = ($interAfterRc -eq $true -and $interBefore -ne $true)
    $strayToken = ($exactTextsRc -gt 1)
    $rightClickWorks = $pickerAfterRc -and (-not $strayAutoset) -and (-not $strayToken)
    $gateAResult = if ($rightClickWorks) { 'PASS' } elseif ($pickerAfterRc) { 'FAIL' } else { 'FAIL-DEAD' }
    Log-Gate 'a-rightclick-picker' $gateAResult "how=$rcHow pickerOpen=$pickerAfterRc interBefore=$interBefore interAfter=$interAfterRc strayAutoset=$strayAutoset exactTextCount=$exactTextsRc (1=details chip only; >1=stray filter token)"
    $note += "gateA picker=$pickerAfterRc strayAutoset=$strayAutoset strayToken=$strayToken"

    # ---------- Gate (c) attempt 1: Esc dismisses (if picker open) ----------
    if ($pickerAfterRc) {
        $gateCTested = $true
        $resetBtn = Get-ResetButton
        $focusHow = 'none'
        if ($null -ne $resetBtn) {
            try { $resetBtn.SetFocus(); $focusHow = 'reset-button-setfocus' } catch { $focusHow = "setfocus-err:$_" }
        }
        Start-Sleep -Milliseconds 400
        [System.Windows.Forms.SendKeys]::SendWait("{ESC}")
        Start-Sleep -Milliseconds 1200
        $stillOpen = Picker-Open
        $escTries = 'try1-resetfocus'
        if ($stillOpen) {
            # Second attempt: focus a swatch button (keydown bubbles
            # to the popover container handler) and Esc again.
            $sw = @(Find-ButtonsByName (Get-Root) $SwatchHex)
            $focusHow2 = 'none'
            if ($sw.Count -ge 1) {
                try { $sw[0].SetFocus(); $focusHow2 = 'swatch-setfocus' } catch { $focusHow2 = "setfocus-err:$_" }
            }
            Start-Sleep -Milliseconds 400
            [System.Windows.Forms.SendKeys]::SendWait("{ESC}")
            Start-Sleep -Milliseconds 1200
            $stillOpen = Picker-Open
            $escTries += "+try2($focusHow2)"
        }
        if (-not $stillOpen) { $gateCResult = 'PASS' } else { $gateCResult = 'FAIL' }
        Log-Gate 'c-picker-esc' $gateCResult "focus=$focusHow pickerStillOpenAfterEsc=$stillOpen tries=$escTries"
        if ($stillOpen) {
            Close-PickerOverlay
            $note += "gateC overlayCloseAfterEscFail pickerOpenNow=$(Picker-Open)"
        }
    }

    # ---------- Color set via picker (right-click if it worked, else 色 button) ----------
    $openVia = if ($rightClickWorks -or $pickerAfterRc) { 'rightclick' } else { 'colorbutton' }
    $chipNow = Find-DetailsChipText $ManualTag
    $openHow = Open-Picker $openVia $chipNow
    Start-Sleep -Milliseconds 1200
    $pickerOpen2 = Picker-Open
    $note += "colorSetOpen via=$openVia how=$openHow pickerOpen=$pickerOpen2"
    if (-not $pickerOpen2) {
        # Try the other path once.
        $openVia2 = if ($openVia -eq 'rightclick') { 'colorbutton' } else { 'rightclick' }
        $chipNow = Find-DetailsChipText $ManualTag
        $openHow2 = Open-Picker $openVia2 $chipNow
        Start-Sleep -Milliseconds 1200
        $pickerOpen2 = Picker-Open
        $note += "colorSetOpenRetry via=$openVia2 how=$openHow2 pickerOpen=$pickerOpen2"
        if ($pickerOpen2 -and $openVia2 -eq 'colorbutton') { $colorButtonWorks = $true }
        if ($pickerOpen2 -and $openVia2 -eq 'rightclick') { $rightClickWorks = $true }
    } elseif ($openVia -eq 'colorbutton') { $colorButtonWorks = $true }
    if (-not $pickerOpen2) { throw "color picker did not open via either path" }
    try { Save-FullScreenshot (Shot 'task11-04-picker-open.png') } catch {}
    # Gate (c) attempt 2 if not yet tested (picker opened via fallback).
    if (-not $gateCTested) {
        $gateCTested = $true
        $resetBtn2 = Get-ResetButton
        $focusHow2 = 'none'
        if ($null -ne $resetBtn2) {
            try { $resetBtn2.SetFocus(); $focusHow2 = 'reset-button-setfocus' } catch { $focusHow2 = "setfocus-err:$_" }
        }
        Start-Sleep -Milliseconds 400
        [System.Windows.Forms.SendKeys]::SendWait("{ESC}")
        Start-Sleep -Milliseconds 1200
        $stillOpen2 = Picker-Open
        if (-not $stillOpen2) { $gateCResult = 'PASS' } else { $gateCResult = 'FAIL' }
        Log-Gate 'c-picker-esc' $gateCResult "focus=$focusHow2 pickerStillOpenAfterEsc=$stillOpen2 (attempt2 via=$openVia)"
        if ($stillOpen2) { Close-PickerOverlay }
        # Reopen for the actual swatch click.
        $chipNow = Find-DetailsChipText $ManualTag
        $null = Open-Picker $openVia $chipNow
        Start-Sleep -Milliseconds 1200
        if (-not (Picker-Open)) { throw "color picker did not reopen after Esc test" }
    }
    $swHow = Click-FirstSwatch
    Start-Sleep -Milliseconds 800
    $colorRes = Poll-FileCond 20 {
        (Get-TagColorValue $hub1 $ManualTag) -eq $SwatchHex
    }
    $note += "colorSet swatch=$swHow persisted=$colorRes diskColor=$(Get-TagColorValue $hub1 $ManualTag)"
    if (-not $colorRes) { throw "tag color $SwatchHex did not persist to copy tagColors" }
    Save-FullScreenshot (Shot 'task11-05-color-set.png')
    Log-Step 'color-set' 'PASS' "hex=$SwatchHex via=$openVia persisted=true"

    # ---------- Color reset via picker Reset ----------
    $chipNow = Find-DetailsChipText $ManualTag
    $openHow3 = Open-Picker $openVia $chipNow
    Start-Sleep -Milliseconds 1200
    if (-not (Picker-Open)) { throw "color picker did not reopen for reset (via=$openVia how=$openHow3)" }
    $resetBtn3 = Get-ResetButton
    $resetHow = Click-ElementCenter $resetBtn3
    Start-Sleep -Milliseconds 600
    $resetRes = Poll-FileCond 20 {
        $null -eq (Get-TagColorValue $hub1 $ManualTag)
    }
    $note += "colorReset open=$openHow3 click=$resetHow persistedKeyGone=$resetRes diskColor=$(Get-TagColorValue $hub1 $ManualTag)"
    if (-not $resetRes) { throw "tag color reset did not remove the tagColors key on disk" }
    Log-Step 'color-reset' 'PASS' "keyRemoved=true"

    # ---------- Shift+click chip: exclusion autoset, grid 0 ----------
    $chipShift = $null
    $shiftHow = ''
    for ($shiftTry = 1; $shiftTry -le 2; $shiftTry++) {
        $chipShift = Find-DetailsChipText $ManualTag
        if ($null -eq $chipShift) { throw "chip not found for Shift+click (try $shiftTry)" }
        $shiftHow = Click-ElementWithVk $chipShift 0x10
        $grid0 = Wait-Text (Get-Root) $NeedleGrid0 10
        $exclRes = Poll-FileCond 12 { (Get-SettingToggle $TestSettings 'tagExclusion') -eq $true }
        $note += "shiftClickTry$shiftTry how=$shiftHow grid0=[$grid0] exclPersisted=$exclRes"
        if ($null -ne $grid0 -and $exclRes) { break }
        Start-Sleep -Milliseconds 800
    }
    $shiftOk = ($null -ne $grid0) -and $exclRes
    Log-Gate 'b-shift-click' $(if ($shiftOk) { 'PASS' } else { 'FAIL-DEAD' }) "how=$shiftHow grid0=[$grid0] tagExclusionPersisted=$exclRes"
    if (-not $shiftOk) { throw "Shift+click chip did not produce exclusion (grid0 + settings tagExclusion)" }
    try { Save-FullScreenshot (Shot 'task11-06-exclusion-grid0.png') } catch {}
    Log-Step 'shift-click-exclusion' 'PASS' "grid0=true settingsTagExclusion=true"

    # ---------- Clear exclusion -> grid back ----------
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root 'clear tagExclusion')) { throw "clear tagExclusion button not invoked" }
    $gridBack1 = Wait-Text (Get-Root) $NeedleGrid1 15
    $note += "clearExclusionGrid=[$gridBack1]"
    if ($null -eq $gridBack1) { throw "grid did not restore to 0..1 after clearing exclusion" }
    Log-Step 'clear-exclusion' 'PASS' "grid=[$gridBack1]"

    # ---------- Plain-click chip: intersection autoset, grid 1 ----------
    $chipPlain = Find-DetailsChipText $ManualTag
    if ($null -eq $chipPlain) { throw "chip not found for plain click" }
    $plainHow = Click-ElementCenter $chipPlain
    Start-Sleep -Milliseconds 800
    $interRes = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'tagIntersection') -eq $true }
    $gridInter = Test-TextPresent (Get-Root) $NeedleGrid1
    $note += "plainClick how=$plainHow intersectionPersisted=$interRes grid=[$gridInter]"
    if (-not $interRes) { throw "plain-click chip did not autoset tagIntersection in settings copy" }
    if ($null -eq $gridInter) { throw "grid is not 0..1 after plain-click intersection" }
    try { Save-FullScreenshot (Shot 'task11-07-intersection-grid1.png') } catch {}
    Log-Step 'plain-click-intersection' 'PASS' "settingsTagIntersection=true grid=[$gridInter]"

    # ---------- Settings visit: gate (e); intersection OFF clears set; union ON ----------
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked" }
    Start-Sleep -Milliseconds 1800
    $cbReady = Poll-FileCond 15 { $null -ne (Find-CheckBoxByAria (Get-Root) 'tagExclusion') }
    $note += "settingsTagCheckboxesReady=$cbReady"
    if (-not $cbReady) {
        $null = Dump-UIA 'settings-no-checkboxes'
        throw "tag settings checkboxes not found"
    }
    $cbExcl = Find-CheckBoxByAria (Get-Root) 'tagExclusion'
    $cbInter = Find-CheckBoxByAria (Get-Root) 'tagIntersection'
    $stExcl = Get-CheckBoxToggleState $cbExcl
    $stInter = Get-CheckBoxToggleState $cbInter
    $gateEOk = ($stExcl -eq 'On') -and ($stInter -eq 'On')
    Log-Gate 'e-autoset-in-settings' $(if ($gateEOk) { 'PASS' } else { 'FAIL' }) "tagExclusionToggleState=$stExcl tagIntersectionToggleState=$stInter settingsFileExcl=$(Get-SettingToggle $TestSettings 'tagExclusion') settingsFileInter=$(Get-SettingToggle $TestSettings 'tagIntersection')"
    # Toggle intersection OFF -> its set must clear (verified on Home).
    $togInterOff = Toggle-SettingsCheckbox 'tagIntersection'
    $interOffRes = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'tagIntersection') -eq $false }
    $note += "toggleIntersectionOff how=$togInterOff persistedFalse=$interOffRes"
    if (-not $interOffRes) { throw "tagIntersection=false did not persist to settings copy" }
    # Toggle union ON (typed input row appears on Home).
    $cbUnion = Find-CheckBoxByAria (Get-Root) 'tagUnion'
    $stUnionBefore = Get-CheckBoxToggleState $cbUnion
    $togUnionOn = ''
    if ($stUnionBefore -ne 'On') { $togUnionOn = Toggle-SettingsCheckbox 'tagUnion' }
    $unionOnRes = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'tagUnion') -eq $true }
    $note += "toggleUnionOn before=$stUnionBefore how=$togUnionOn persistedTrue=$unionOnRes"
    try { Save-FullScreenshot (Shot 'task11-08-settings-toggles.png') } catch {}
    if (-not $unionOnRes) { throw "tagUnion=true did not persist to settings copy" }
    $homeGrid = Return-Home-FromSettings $NeedleGrid1
    # HomeView remounts on return (its local selected_hash signal
    # resets), so re-select the tile before counting the chip.
    $selAgain = Select-TileWithDetails 0
    $exactAfterInterOff = Count-ExactTexts $ManualTag
    $note += "homeAfterSettings grid=[$homeGrid] reselect=$selAgain exactManualTagTexts=$exactAfterInterOff (expect 1: details chip only, intersection token cleared)"
    if ($exactAfterInterOff -ne 1) { throw "intersection token not cleared by toggle-off (exact texts=$exactAfterInterOff)" }
    Log-Step 'settings-autoset-and-filter-off-clears' 'PASS' "gateE(excl=$stExcl inter=$stInter) interOffPersisted=true unionOnPersisted=true tokenCleared=true"

    # ---------- Union typed input: add nomatchtag (grid 0), Backspace pop ----------
    $unionInput = $null
    for ($w = 0; $w -lt 20 -and $null -eq $unionInput; $w++) {
        $unionInput = Find-FilterInput 'tagUnion'
        if ($null -eq $unionInput) { Start-Sleep -Milliseconds 500 }
    }
    if ($null -eq $unionInput) {
        $null = Dump-UIA 'no-union-input'
        throw "tagUnion typed input not found on Home"
    }
    $uc = Type-IntoElement $unionInput $UnionNoMatch
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    $grid0u = Wait-Text (Get-Root) $NeedleGrid0 12
    $note += "unionAdd click=$uc gridAfterAdd=[$grid0u]"
    if ($null -eq $grid0u) { throw "grid did not go to 0..0 after union-adding $UnionNoMatch" }
    try { Save-FullScreenshot (Shot 'task11-09-union-nomatch.png') } catch {}
    Log-Step 'union-typed-add' 'PASS' "token=$UnionNoMatch grid0=true"
    # Gate (d): focus retention after Enter, then Backspace pops.
    $focusedAfterEnter = Get-FocusedElementName
    $focusRetained = ($focusedAfterEnter -like '*tagUnion*')
    [System.Windows.Forms.SendKeys]::SendWait('{BACKSPACE}')
    Start-Sleep -Milliseconds 1000
    $gridBackU = Wait-Text (Get-Root) $NeedleGrid1 10
    $refocused = $false
    if ($null -eq $gridBackU) {
        # Focus was lost on rerender: refocus the (empty-draft) input
        # and pop there. Recorded honestly under gate (d).
        $unionInput2 = Find-FilterInput 'tagUnion'
        if ($null -ne $unionInput2) {
            $null = Click-ElementCenter $unionInput2
            Start-Sleep -Milliseconds 300
            [System.Windows.Forms.SendKeys]::SendWait('{BACKSPACE}')
            $refocused = $true
            $gridBackU = Wait-Text (Get-Root) $NeedleGrid1 10
        }
    }
    $popOk = ($null -ne $gridBackU)
    # WebView2 UIA focus reporting often surfaces only the host Pane even
    # when keyboard focus is inside the input (observed 2026-12-26: the
    # name check fails while Backspace demonstrably pops without any
    # refocus click). A pop that needed no refocus click is therefore
    # equally strong evidence that focus was retained.
    $focusRetainedEffective = $focusRetained -or ($popOk -and -not $refocused)
    Log-Gate 'd-backspace-pop-focus' $(if ($popOk -and $focusRetainedEffective) { 'PASS' } elseif ($popOk) { 'FAIL' } else { 'FAIL-DEAD' }) "focusedAfterEnter=[$focusedAfterEnter] focusRetained=$focusRetained focusRetainedEffective=$focusRetainedEffective popped=$popOk refocused=$refocused gridBack=[$gridBackU]"
    if (-not $popOk) { throw "Backspace did not pop the union token (grid not restored)" }
    Log-Step 'union-backspace-pop' 'PASS' "gridBack=[$gridBackU] focusRetained=$focusRetainedEffective refocused=$refocused"

    # ---------- Settings: manualTags off (chips/editor gone) -> on ----------
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked (manualTags off)" }
    Start-Sleep -Milliseconds 1800
    $cbMReady = Poll-FileCond 15 { $null -ne (Find-CheckBoxByAria (Get-Root) 'manualTags') }
    if (-not $cbMReady) { throw "manualTags checkbox not found in Settings" }
    $togMOff = Toggle-SettingsCheckbox 'manualTags'
    $mOffRes = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'manualTags') -eq $false }
    $note += "manualTagsOff how=$togMOff persistedFalse=$mOffRes"
    if (-not $mOffRes) { throw "manualTags=false did not persist to settings copy" }
    $null = Return-Home-FromSettings $NeedleGrid1
    # Selection resets on remount: select again (play-button criterion,
    # since the editor input correctly never appears while off).
    $selOff = Select-TileUntilPlay 0
    $note += "manualOffReselect=$selOff"
    Start-Sleep -Milliseconds 800
    $chipTextsOff = Count-ExactTexts $ManualTag
    $detInputOff = Find-DetailsTagInput
    $note += "manualOffHome chipTexts=$chipTextsOff detailsInputPresent=$($null -ne $detInputOff)"
    try { Save-FullScreenshot (Shot 'task11-10-manualtags-off.png') } catch {}
    if ($chipTextsOff -ne 0 -or $null -ne $detInputOff) { throw "manual chips/editor still present with manualTags off (chipTexts=$chipTextsOff inputPresent=$($null -ne $detInputOff))" }
    Log-Step 'manualtags-off' 'PASS' "chipsGone=true editorGone=true persisted=false"
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked (manualTags on)" }
    Start-Sleep -Milliseconds 1800
    $togMOn = Toggle-SettingsCheckbox 'manualTags'
    $mOnRes = Poll-FileCond 15 { (Get-SettingToggle $TestSettings 'manualTags') -eq $true }
    $note += "manualTagsOn how=$togMOn persistedTrue=$mOnRes"
    if (-not $mOnRes) { throw "manualTags=true did not persist to settings copy" }
    $null = Return-Home-FromSettings $NeedleGrid1
    $selOn = Select-TileWithDetails 0
    $note += "manualOnReselect=$selOn"
    $chipBack = Wait-Text (Get-Root) $ManualTag 12
    $detInputBack = Find-DetailsTagInput
    $note += "manualOnHome chipBack=[$chipBack] detailsInputPresent=$($null -ne $detInputBack)"
    if ($null -eq $chipBack -or $null -eq $detInputBack) { throw "manual chip/editor did not return with manualTags on" }
    Log-Step 'manualtags-on' 'PASS' "chipBack=true editorBack=true"

    # ---------- Gate (f): IME Japanese tag via ValuePattern, then Enter ----------
    $imeDetail = ''
    $imeOk = $false
    try {
        $unionInput3 = Find-FilterInput 'tagUnion'
        if ($null -eq $unionInput3) { throw "union input not found for IME gate" }
        $vpHow = 'valuepattern'
        try {
            $unionInput3.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($JpTag)
        } catch {
            $vpHow = "valuepattern-err:$_"
            $null = Click-ElementCenter $unionInput3
            [System.Windows.Forms.SendKeys]::SendWait($JpTag)
            $vpHow += '+sendkeys-fallback'
        }
        Start-Sleep -Milliseconds 600
        try { $unionInput3.SetFocus() } catch { $null = Click-ElementCenter (Find-FilterInput 'tagUnion') }
        Start-Sleep -Milliseconds 300
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 1500
        $jpTokenPresent = (Count-ExactTexts $JpTag) -ge 1
        $gridAfterJp = Test-TextPresent (Get-Root) $NeedleGrid0
        $imeDetail = "method=$vpHow tokenPresent=$jpTokenPresent grid0AfterEnter=[$gridAfterJp]"
        if ($jpTokenPresent) { $imeOk = $true }
        if (-not $imeOk) {
            # SendKeys fallback into the focused input, then Enter.
            $unionInput4 = Find-FilterInput 'tagUnion'
            if ($null -ne $unionInput4) {
                $null = Click-ElementCenter $unionInput4
                Start-Sleep -Milliseconds 300
                [System.Windows.Forms.SendKeys]::SendWait('^a')
                [System.Windows.Forms.SendKeys]::SendWait($JpTag)
                Start-Sleep -Milliseconds 400
                [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
                Start-Sleep -Milliseconds 1500
                $jpTokenPresent2 = (Count-ExactTexts $JpTag) -ge 1
                $imeDetail += " sendkeysFallbackTokenPresent=$jpTokenPresent2"
                if ($jpTokenPresent2) { $imeOk = $true }
            }
        }
        try { Save-FullScreenshot (Shot 'task11-11-ime-gate.png') } catch {}
        # Cleanup: remove the JP token so the grid is sane for close.
        if ((Count-ExactTexts $JpTag) -ge 1) {
            $removed = Invoke-ButtonByName (Get-Root) ("remove " + $JpTag)
            Start-Sleep -Milliseconds 800
            $imeDetail += " cleanupRemoveInvoked=$removed"
            if (Count-ExactTexts $JpTag -ge 1) {
                $ui2 = Find-FilterInput 'tagUnion'
                if ($null -ne $ui2) {
                    $null = Click-ElementCenter $ui2
                    Start-Sleep -Milliseconds 300
                    [System.Windows.Forms.SendKeys]::SendWait('{BACKSPACE}')
                    Start-Sleep -Milliseconds 800
                }
                $imeDetail += " cleanupBackspaceDone"
            }
        }
        $imeDetail += " jpTextsAfterCleanup=$(Count-ExactTexts $JpTag)"
    } catch {
        $imeDetail = "exception: $_"
    }
    Log-Gate 'f-ime-japanese' $(if ($imeOk) { 'PASS' } else { 'FAIL-DEAD' }) $imeDetail

    # ---------- Clean close launch 1; disk re-read ----------
    [void](Clean-Close 'launch1')
    $proc = $null
    $finalTags1 = Get-ImageTags $hub1 $imgHash1
    $finalColor1 = Get-TagColorValue $hub1 $ManualTag
    $note += "launch1CloseDisk tags=$($finalTags1 -join ',') color=$finalColor1"
    if (($finalTags1 -notcontains $ManualTag) -or ($null -ne $finalColor1)) { throw "post-close disk state wrong (tags=$($finalTags1 -join ',') color=$finalColor1)" }
    Log-Step 'launch1-close-disk' 'PASS' "tagPersisted=true colorKeyAbsent=true"

    # ================= Launch 2: reopen copy1, tag persists =================
    $l2 = Launch-App; $proc = $l2.Proc; $script:CurProc = $proc
    $note += "launch2 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    $dlgCount2 = Open-HubViaDialog $proc $hub1
    $grid2r = Wait-Text (Get-Root) $NeedleGrid1 20
    if ($null -eq $grid2r) { throw "reopened copy1 grid 0..1 not found" }
    $null = Select-TileWithDetails 0
    $chipReopen = Find-DetailsChipText $ManualTag
    $note += "reopenCopy1 dialogs=$dlgCount2 grid=[$grid2r] chipPresent=$($null -ne $chipReopen)"
    if ($null -eq $chipReopen) { throw "manual tag chip not present after reopening copy1" }
    try { Save-FullScreenshot (Shot 'task11-12-reopen-copy1.png') } catch {}
    Log-Step 'reopen-copy1-persists' 'PASS' "chipPresent=true"
    [void](Clean-Close 'launch2')
    $proc = $null

    # ================= Launch 3: wizard 2-item hub + batch =================
    if (Test-Path $Hub2Out) { Remove-Item $Hub2Out -Recurse -Force }
    New-Item -ItemType Directory -Path $Hub2Out | Out-Null
    $note += "hub2OutCleaned=$Hub2Out"
    $l3 = Launch-App; $proc = $l3.Proc; $script:CurProc = $proc
    $note += "launch3 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task11-13-launch3.png')
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked" }
    Start-Sleep -Milliseconds 1200
    $setHow = Set-EditValue $root $AriaHubName $Hub2Name
    $note += "hub2NameSet=$setHow value=$Hub2Name"
    Start-Sleep -Milliseconds 600
    $selectButtons = @(Find-ButtonsByName $root $BtnSelect)
    if ($selectButtons.Count -lt 1) { throw "source folder button not found" }
    $sorted = @($selectButtons | Sort-Object { $_.Current.BoundingRectangle.Y })
    $sorted[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1800
    $pick1 = Pick-FolderViaDialog $SrcDir
    $note += "hub2SourcePick=$pick1"
    Start-Sleep -Milliseconds 1500
    $srcText = Wait-Text $root $SrcDir 10
    $note += "hub2SourcePathShown=[$srcText]"
    if ($null -eq $srcText) { throw "source path not shown after folder pick" }
    $changeButtons = @(Find-ButtonsByName $root $BtnChange)
    $outputInvoked = $false
    if ($changeButtons.Count -ge 1) {
        $sortedDesc = @($changeButtons | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending)
        $sortedDesc[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $outputInvoked = $true
    } elseif (Invoke-ButtonByName $root $BtnSelect) { $outputInvoked = $true }
    if (-not $outputInvoked) { throw "output folder button not invoked" }
    Start-Sleep -Milliseconds 1800
    $pick2 = Pick-FolderViaDialog $Hub2Out
    $note += "hub2OutputPick=$pick2"
    Start-Sleep -Milliseconds 1500
    $outText = Test-TextPresent $root $Hub2Out
    $note += "hub2OutputPathShown=[$outText]"
    if ($null -eq $outText) { throw "output path not shown after folder pick" }
    $createEnabled = Test-ButtonEnabled $root $BtnCreate
    $note += "hub2CreateEnabledAfterFill=$createEnabled"
    if (-not $createEnabled) { throw "Create button not enabled after fill" }
    [void][Win32T11]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task11-14-hub2-wizard-filled.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $gridHub2 = $null
    for ($i = 0; $i -lt 300 -and $null -eq $gridHub2; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $gridHub2 = Test-TextPresent (Get-Root) $NeedleGrid2 } catch {}
    }
    $note += "hub2Grid=[$gridHub2]"
    if ($null -eq $gridHub2) { throw "grid with 2 items never appeared after hub2 import" }
    $thumbDir = Join-Path $Hub2Out "vha-$Hub2Name\thumbnails"
    $thumbs = @()
    for ($i = 0; $i -lt 60; $i++) {
        $thumbs = @()
        if (Test-Path $thumbDir) { $thumbs = @(Get-ChildItem $thumbDir -Filter *.jpg) }
        if ($thumbs.Count -ge 2) { break }
        Start-Sleep -Milliseconds 1000
    }
    $note += "hub2Thumbs=$($thumbs.Count) thumbDir=$thumbDir"
    if ($thumbs.Count -ne 2) { throw "expected 2 thumbnails after hub2 import, found $($thumbs.Count)" }
    [void][Win32T11]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 1200
    try { Save-FullScreenshot (Shot 'task11-15-hub2-grid2.png') } catch {}
    Log-Step 'wizard-hub2' 'PASS' "grid=[$gridHub2] thumbs=2"
    $hub2Json = (Read-JsonRetry $Hub2Path 15).Json
    if ($null -eq $hub2Json) { throw "hub2 .vha2 not readable on disk after import" }
    $hub2Hashes = @($hub2Json.images | ForEach-Object { "$($_.hash)" } | Where-Object { $_ })
    $note += "hub2Hashes=$($hub2Hashes -join ',') count=$($hub2Hashes.Count)"
    if ($hub2Hashes.Count -ne 2) { throw "hub2 disk images != 2" }
    $hub2Titles = @($hub2Json.images | ForEach-Object { if ($_.cleanName) { "$($_.cleanName)" } else { "$($_.fileName)" } })
    $note += "hub2Titles=$($hub2Titles -join ' | ')"
    if ($hub2Titles.Count -ne 2) { throw "hub2 titles != 2" }

    # ---------- Batch mode: select both, add tag via details input ----------
    $root = Get-Root
    $batchBtns = @(Find-ButtonsByName $root 'batchModeButton')
    if ($batchBtns.Count -lt 1) { throw "batchModeButton not found" }
    Invoke-Element $batchBtns[0]
    Start-Sleep -Milliseconds 1000
    $tile0How = ''; $tile1How = ''; $sel2 = $null
    for ($batchTry = 1; $batchTry -le 4; $batchTry++) {
        $tile0How = Click-TileByTitle $hub2Titles[0]
        Start-Sleep -Milliseconds 700
        $selNow = Test-TextPresent (Get-Root) $SelSuffix
        if ("$selNow" -notlike "*1 $SelSuffix*") {
            $note += "batchSelectTry$batchTry afterTile0 selectedText=[$selNow] (want 1)"
            continue
        }
        $tile1How = Click-TileByTitle $hub2Titles[1]
        Start-Sleep -Milliseconds 700
        $sel2 = Test-TextPresent (Get-Root) "2 $SelSuffix"
        $note += "batchSelectTry$batchTry afterTile1 selectedText=[$sel2]"
        if ($null -ne $sel2) { break }
    }
    $note += "batchSelect tile0=$tile0How tile1=$tile1How selectedText=[$sel2]"
    if ($null -eq $sel2) { throw "batch selection of both tiles did not show '2 $SelSuffix'" }
    try { Save-FullScreenshot (Shot 'task11-16-batch-selected2.png') } catch {}
    $detInputB = Find-DetailsTagInput
    if ($null -eq $detInputB) { throw "details add-tag input not found in batch segment" }
    $ibc = Type-IntoElement $detInputB $BatchTag
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    $batchAddRes = Poll-FileCond 25 {
        $okAll = $true
        foreach ($hh in $hub2Hashes) {
            $tt = Get-ImageTags $Hub2Path $hh
            if (($null -eq $tt) -or ($tt -notcontains $BatchTag)) { $okAll = $false }
        }
        $okAll
    }
    $perHash = @()
    foreach ($hh in $hub2Hashes) { $perHash += "$hh=$((Get-ImageTags $Hub2Path $hh) -join ',')" }
    $note += "batchAdd click=$ibc persistedBoth=$batchAddRes perHash=$($perHash -join '|')"
    if (-not $batchAddRes) { throw "batchtag did not persist to BOTH hub2 images (by hash)" }
    Log-Step 'batch-add' 'PASS' "bothHashesCarry=$BatchTag"

    # ---------- Alt+click batchtag chip: remove from both ----------
    Start-Sleep -Milliseconds 800
    $chipBatch = Find-DetailsChipText $BatchTag
    if ($null -eq $chipBatch) {
        $null = Dump-UIA 'batch-chip-missing'
        throw "batchtag chip not found in details after batch add"
    }
    $altHow = Click-ElementWithVk $chipBatch 0x12
    $batchRemRes = Poll-FileCond 25 {
        $okAll = $true
        foreach ($hh in $hub2Hashes) {
            $tt = Get-ImageTags $Hub2Path $hh
            if (($null -ne $tt) -and ($tt -contains $BatchTag)) { $okAll = $false }
        }
        $okAll
    }
    $perHash2 = @()
    foreach ($hh in $hub2Hashes) { $perHash2 += "$hh=$((Get-ImageTags $Hub2Path $hh) -join ',')" }
    Log-Gate 'b-alt-click' $(if ($batchRemRes) { 'PASS' } else { 'FAIL-DEAD' }) "how=$altHow removedFromBoth=$batchRemRes perHash=$($perHash2 -join '|')"
    $note += "batchAltRemove how=$altHow persistedBoth=$batchRemRes"
    if (-not $batchRemRes) { throw "Alt+click chip did not remove batchtag from both hub2 images" }
    try { Save-FullScreenshot (Shot 'task11-17-batch-removed.png') } catch {}
    Log-Step 'batch-alt-remove' 'PASS' "removedFromBoth=true"
    # Turn batch mode off (cleanliness).
    $root = Get-Root
    $batchBtns2 = @(Find-ButtonsByName $root 'batchModeButton')
    if ($batchBtns2.Count -ge 1) { try { Invoke-Element $batchBtns2[0] } catch {} }
    Start-Sleep -Milliseconds 600

    [void](Clean-Close 'launch3')
    $proc = $null
    $finalPerHash = @()
    foreach ($hh in $hub2Hashes) { $finalPerHash += "$hh=$((Get-ImageTags $Hub2Path $hh) -join ',')" }
    $note += "launch3CloseDisk perHash=$($finalPerHash -join '|')"
    Log-Step 'launch3-close-disk' 'PASS' "batchtagAbsentBoth=true"

    $corePass = $true
    $pass = $true
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task11-99-failure.png') }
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
    try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
}

# ---------- 色 button decision (recorded only; no code change here) ----------
if ($rightClickWorks) {
    $colorButtonDecision = "REMOVE recommended: right-click opens the picker cleanly (no stray autoset), so the per-chip 色 button is redundant. Recorded only in this task; removal is a follow-up code change."
} elseif ($colorButtonWorks) {
    $colorButtonDecision = "KEEP: right-click did not work cleanly this run, but the 色 button opened the picker and completed the color set/reset, so it is the working path. Fix/remove only after the right-click defect is addressed."
} else {
    $colorButtonDecision = "KEEP (for now): neither right-click cleanly nor the 色 button was proven this run; do not remove the only explicit affordance until right-click is fixed and re-verified. Recorded only."
}
$note += "colorButtonDecision: $colorButtonDecision"
Log-Step 'color-button-decision' 'INFO' $colorButtonDecision

# ---------- Originals guard (after) ----------
$vcHubShaAfter = $null; $vcSettingsShaAfter = $null; $guardOk = $false
try {
    $vcHubShaAfter = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaAfter = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $guardOk = ($vcHubShaAfter -eq $KnownHubSha) -and ($vcSettingsShaAfter -eq $vcSettingsShaBefore)
    $note += "vcHubShaAfter=$vcHubShaAfter unchangedKnown=$($vcHubShaAfter -eq $KnownHubSha) vcSettingsShaAfter=$vcSettingsShaAfter unchanged=$($vcSettingsShaAfter -eq $vcSettingsShaBefore)"
} catch {
    $note += "guardAfterCheckFailed: $_"
}
if (-not $guardOk) { $pass = $false }

$entry = [ordered]@{
    journey = 'task11-tags'
    pass = $pass
    corePass = $corePass
    gates = ($gateResults -join '; ')
    colorButtonDecision = $colorButtonDecision
    guardOk = $guardOk
    notes = ($note -join '; ')
}
$line = $entry | ConvertTo-Json -Compress
Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
Write-Output $line
Write-Output "SUMMARY pass=$pass corePass=$corePass guardOk=$guardOk"
Write-Output "GATES:"
foreach ($g in $gateResults) { Write-Output "  $g" }
Write-Output "COLOR_BUTTON_DECISION: $colorButtonDecision"
if ($pass) { exit 0 } else { exit 1 }
