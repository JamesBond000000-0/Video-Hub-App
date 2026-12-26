# Task 22 (context-menu plan, Task 7): GUI verification of the grid
# context menu (right-click shell, favorite toggle, Ctrl+click
# multiselect header, bulk tag add, delete-cancel, delete-one).
#
# Fixture: task17-metadata.ps1's pattern - a wizard-created throwaway
# hub from COPIES of the two designated dioxus-spike-videos mp4s
# placed FLAT in a fresh temp source dir (the visual-check2 fixture
# carries a single item, and every multiselect leg needs >= 2). The
# spike folder itself is only LISTED and READ (copied); listing +
# per-file SHA asserted before/after. The app runs against a fresh
# temp portable settings COPY via PORTABLE_EXECUTABLE_DIR.
#
# Why not the Home -> open-hub dialog: that native dialog focus path
# is a known pre-existing baseline failure in this environment
# (task10/task17 evidence). The wizard import is the same 2-item
# setup task17 uses and it works here; the hub is then already open.
#
# Every persisted claim is verified by RE-READING the copy hub .vha2
# from disk (matched by hash), never by trusting UIA text alone:
#   (1) right-click tile A -> menu appears (削除 entry exposed).
#   (2) click お気に入り切替 -> disk stars==5.5; Files view row A's
#       heart is the lit ♥ (aria-label お気に入りを取り消す) while B
#       keeps お気に入りに追加.
#   (3) plain-click A (clears the batch set), Ctrl+click A, Ctrl+click
#       B, right-click A -> menu header contains 2件.
#   (4) type a tag into タグを追加 + Enter -> BOTH disk images carry
#       the tag.
#   (5) 削除 -> confirmation -> キャンセル -> both source files still
#       exist.
#   (6) plain-click B, right-click B (header 1件) -> 削除 -> confirm
#       -> B's disk entry pruned (hub::save drops deleted elements),
#       grid count 2 -> 1, source file gone (recycle-bin presence
#       recorded).
# Light + dark menu screenshots are captured from the run itself: the
# menu is shot under the current theme, then the app is closed, the
# settings COPY's darkMode is flipped, and it relaunches with the hub
# as argv (task21 cold-open pattern; the 'd' shortcut proved unreliable
# here). The committed shots land in gate-regression/ui-redesign/
# (task22-menu-light.png, task22-menu-dark.png) with names derived
# from the ACTUAL theme, and their mean luma is asserted (dark < 120
# and light - dark > 60) so a run where the app ignored darkMode could
# never pass this leg or overwrite the dark artifact with a light shot.
# Evidence (JSONL + journey screenshots + UIA dumps) -> task22-out/
# (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

# Japanese labels as codepoints (never depend on the console codepage).
$BtnHome       = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard     = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings   = JP @(0x8A2D,0x5B9A)
$BtnPersons    = JP @(0x4EBA,0x7269)
$BtnStats      = JP @(0x7D71,0x8A08)
$BtnBackHome   = JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)
$AriaHubName   = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect     = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange     = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate     = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$MenuDelete    = JP @(0x524A,0x9664)
$MenuFavorite  = JP @(0x304A,0x6C17,0x306B,0x5165,0x308A,0x5207,0x66FF)
$TagPlaceholder= JP @(0x30BF,0x30B0,0x3092,0x8FFD,0x52A0)
$BtnCancel     = JP @(0x30AD,0x30E3,0x30F3,0x30BB,0x30EB)
$BtnThumb      = JP @(0x30B5,0x30E0,0x30CD,0x30A4,0x30EB)
$BtnText       = JP @(0x30C6,0x30AD,0x30B9,0x30C8,0x8868,0x793A)
$HeartOn       = JP @(0x304A,0x6C17,0x306B,0x5165,0x308A,0x3092,0x53D6,0x308A,0x6D88,0x3059)
$HeartOff      = JP @(0x304A,0x6C17,0x306B,0x5165,0x308A,0x306B,0x8FFD,0x52A0)
$HeaderSuffix  = JP @(0x4EF6,0x3092,0x5BFE,0x8C61)
$ModalSuffix   = JP @(0x4EF6,0x306E,0x52D5,0x753B)
$BtnDeleteFile = JP @(0x5143,0x30D5,0x30A1,0x30A4,0x30EB,0x3082,0x524A,0x9664,0xFF08,0x30B4,0x30DF,0x7BB1,0x3078,0xFF09)
$TwoItems      = "2$HeaderSuffix"
$OneItem       = "1$HeaderSuffix"
$NeedleGrid2   = '0-2 / 2'

$SpikeDir     = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubName      = 'dioxus task22 hub'
$TagName      = 'task22tag'
$WindowTitle  = 'Video Hub App 3'

$AppDir       = Split-Path $PSScriptRoot -Parent
$Exe          = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir       = Join-Path $PSScriptRoot 'task22-out'
$UiDir        = Join-Path $PSScriptRoot 'ui-redesign'
$SrcDir       = Join-Path $env:TEMP 'opencode\dioxus-task22-src'
$HubOut       = Join-Path $env:TEMP 'opencode\dioxus-task22-hub-out'
$HubPath      = Join-Path $HubOut "$HubName.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task22-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$ResultsJsonl = Join-Path $OutDir 'task22-context-menu-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
New-Item -ItemType Directory -Force -Path $UiDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT22 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T22 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT22 rect);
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
$script:HashA = $null
$script:HashB = $null
$script:TitleA = $null
$script:TitleB = $null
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
    $r = New-Object RECT22
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T22]::GetWindowRect($script:Hwnd, [ref]$r) }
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
function Find-ButtonsByNameExact($root, [string]$name) {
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
        if ([Win32T22]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T22]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T22]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T22]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T22]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-RightClick([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    Start-Sleep -Milliseconds 150
    [Win32T22]::mouse_event(0x0008, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 100
    [Win32T22]::mouse_event(0x0010, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}
function Click-ElementCenter($el) {
    $c = Element-Center $el
    Mouse-Click $c.X $c.Y
    return "click=$($c.X),$($c.Y)"
}
function Key-Down([byte]$vk) { [Win32T22]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T22]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Click-ElementWithVk($el, [byte]$vk) {
    Ensure-Foreground
    $c = Element-Center $el
    Mouse-Move $c.X $c.Y
    Key-Down $vk
    Start-Sleep -Milliseconds 180
    [Win32T22]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T22]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 120
    Key-Up $vk
    Start-Sleep -Milliseconds 400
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
function Invoke-ButtonByExactName($root, [string]$name, [int]$index = 0) {
    for ($attempt = 0; $attempt -lt 6; $attempt++) {
        $r = Get-Root
        if ($null -eq $r) { $r = $root }
        $found = @(Find-ButtonsByNameExact $r $name)
        if ($index -lt $found.Count) {
            try {
                $null = Scroll-IntoView $found[$index]
                Start-Sleep -Milliseconds 250
                $r2 = Get-Root
                $found2 = @(Find-ButtonsByNameExact $r2 $name)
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
        if ($null -ne $dlg2) { [void][Win32T22]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
    $r = New-Object RECT22
    [void][Win32T22]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24; $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}
function Launch-App([string]$hubArg = '') {
    # $hubArg: a .vha2 path as argv[1] (task21 cold-open pattern) so the
    # second (dark) launch opens the hub without the native open dialog.
    if ($hubArg) {
        $p = Start-Process -FilePath $Exe -ArgumentList ('"' + $hubArg + '"') -PassThru
    } else {
        $p = Start-Process -FilePath $Exe -PassThru
    }
    $h = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $h -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $p.Refresh()
        if ($p.HasExited) { throw "app exited during launch, code=$($p.ExitCode)" }
        if ($p.MainWindowTitle -eq $WindowTitle) { $h = $p.MainWindowHandle }
    }
    if ($h -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
    $script:Hwnd = $h
    [void][Win32T22]::SetForegroundWindow($h)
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
    $visibleAtMax = [Win32T22]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T22]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T22]::SetForegroundWindow($h)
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
    # opens a dialog): Persons screen -> Back to Home (task13/15/17 path).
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
function Get-ImageTags($img) {
    $out = @()
    if ($null -eq $img) { return $out }
    foreach ($t in @($img.tags)) {
        if ($null -eq $t) { continue }
        if ($t -is [string]) { $out += $t }
        elseif ($null -ne $t.name) { $out += "$($t.name)" }
        elseif ($null -ne $t.tag) { $out += "$($t.tag)" }
    }
    return $out
}
function Image-HasTag($img, [string]$tag) {
    return (@(Get-ImageTags $img) -contains $tag)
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
function Get-RenderY {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try { if ("$($el.Current.Name)" -match '^\d+-\d+ / \d+') { return [int]$el.Current.BoundingRectangle.Y } } catch {}
    }
    return 0
}
function Get-TileButtonByTitle([string]$title) {
    # The tile/row wrapper is a real UIA Button whose Name IS the
    # aria-label title (task17 dump evidence). Text captions are NOT
    # exposed in this environment, so never match on them.
    $renderY = Get-RenderY
    $cands = @()
    foreach ($b in (Get-Buttons (Get-Root))) {
        try {
            $r = $b.Current.BoundingRectangle
            if ($r.Width -lt 150 -or $r.Height -lt 20) { continue }
            if ($r.Y -le $renderY) { continue }
            if (Title-Matches "$($b.Current.Name)" $title) { $cands += $b }
        } catch {}
    }
    $sorted = @($cands | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
    if ($sorted.Count -ge 1) { return $sorted[0] }
    return $null
}
# ---- context-menu helpers ----
function Menu-IsOpen {
    $r = Get-Root
    if ($null -eq $r) { return $false }
    foreach ($el in (Get-AllElements $r)) {
        try { $n = "$($el.Current.Name)"; if ($n -and $n.Contains($HeaderSuffix)) { return $true } } catch {}
    }
    foreach ($b in @(Find-ButtonsByName $r $MenuFavorite)) { return $true }
    return $false
}
function Get-MenuHeader {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try { $n = "$($el.Current.Name)"; if ($n -and $n.Contains($HeaderSuffix)) { return $n } } catch {}
    }
    return $null
}
function Open-MenuOnTile($tileBtn) {
    if ($null -eq $tileBtn) { return "FAILED tile-not-found" }
    $c = Element-Center $tileBtn
    Mouse-RightClick $c.X $c.Y
    $ok = Poll-FileCond 10 { Menu-IsOpen }
    return "open=$ok at=$($c.X),$($c.Y) tileW=$($c.W) tileH=$($c.H)"
}
function Close-Menu {
    Ensure-Foreground
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    $closed = Poll-FileCond 5 { -not (Menu-IsOpen) }
    if (-not $closed) {
        $wr = Get-WindowRectSafe
        Mouse-Click ([int]($wr.Right - 200)) ([int]($wr.Top + 400))
        $closed = Poll-FileCond 5 { -not (Menu-IsOpen) }
    }
    return $closed
}
function Click-MenuItem([string]$needle) {
    # Menu is open; click the matching entry (Contains: the favorite entry
    # may carry a leading check glyph).
    for ($tryN = 1; $tryN -le 6; $tryN++) {
        $btns = @(Find-ButtonsByName (Get-Root) $needle)
        if ($btns.Count -ge 1) {
            $how = Click-ElementCenter $btns[0]
            Start-Sleep -Milliseconds 700
            return "clicked=$how count=$($btns.Count)"
        }
        Start-Sleep -Milliseconds 400
    }
    return "FAILED no-button [$needle]"
}
function Wait-DeleteModal([int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        $cancel = @(Find-ButtonsByNameExact (Get-Root) $BtnCancel)
        if ($cancel.Count -ge 1) { return $cancel[0] }
        Start-Sleep -Milliseconds 400
    }
    return $null
}
function Click-ButtonNear($needle, $anchor) {
    $ar = $anchor.Current.BoundingRectangle
    $aCy = $ar.Y + $ar.Height / 2
    $best = $null; $bestD = [double]::MaxValue
    foreach ($b in @(Find-ButtonsByNameExact (Get-Root) $needle)) {
        try {
            $r = $b.Current.BoundingRectangle
            $d = [Math]::Abs(($r.Y + $r.Height / 2) - $aCy)
            if ($d -lt $bestD) { $bestD = $d; $best = $b }
        } catch {}
    }
    if ($null -eq $best) { return "FAILED no [$needle] near cancel" }
    $how = Click-ElementCenter $best
    return "clicked=$how dist=$([Math]::Round($bestD,1))"
}
function Find-TagInput {
    # Scope to the context menu: the details pane ALSO has an Edit with
    # the same タグを追加 placeholder (task22 dump evidence), so a global
    # name match would type the tag into the single-item details field.
    $menuEl = $null
    foreach ($m in @(Get-ElementsByType (Get-Root) 'ControlType.Menu')) { $menuEl = $m }
    if ($null -ne $menuEl) {
        try {
            $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)
            $edits = $menuEl.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
            foreach ($e in $edits) {
                try {
                    $n = "$($e.Current.Name)"
                    if ($n -eq $TagPlaceholder -or $n.Contains($TagPlaceholder)) { return $e }
                } catch {}
            }
        } catch {}
        try {
            $mr = $menuEl.Current.BoundingRectangle
            foreach ($e in (Get-Edits (Get-Root))) {
                $r = $e.Current.BoundingRectangle
                if ($r.X -ge $mr.X -and $r.Y -ge $mr.Y -and $r.X -le ($mr.X + $mr.Width) -and $r.Y -le ($mr.Y + $mr.Height)) { return $e }
            }
        } catch {}
    }
    # The context menu is a role=group, so UIA may not expose a Menu
    # control type. Fall back to the tag edit left of the details rail.
    try {
        $root = Get-Root
        $wr = $root.Current.BoundingRectangle
        foreach ($e in (Get-Edits $root)) {
            $r = $e.Current.BoundingRectangle
            $n = "$($e.Current.Name)"
            if ($r.X -lt ($wr.X + $wr.Width * 0.72) -and ($n -eq $TagPlaceholder -or $n.Contains($TagPlaceholder))) { return $e }
        }
    } catch {}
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
function Type-IntoElement($el, [string]$text) {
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
function Test-HeartForTitle([string]$title, [string]$heartName) {
    # Rows/tiles are ordered top-to-bottom and each row carries exactly
    # one heart, so attribute a heart to a row by nearest Y (the wrapper's
    # reported rect can be clipped, so strict rect containment is flaky).
    $row = Get-TileButtonByTitle $title
    if ($null -eq $row) { return "row-not-found" }
    $ry = $row.Current.BoundingRectangle.Y
    $best = $null; $bestD = [double]::MaxValue
    foreach ($b in (Get-Buttons (Get-Root))) {
        try {
            $n = "$($b.Current.Name)"
            if ($n -ne $HeartOn -and $n -ne $HeartOff) { continue }
            $r = $b.Current.BoundingRectangle
            $d = [Math]::Abs(($r.Y + $r.Height / 2) - $ry)
            if ($d -lt $bestD) { $bestD = $d; $best = $n }
        } catch {}
    }
    if ($null -eq $best) { return "heart-not-found" }
    if ($best -eq $heartName) { return "nearest-match dist=$([Math]::Round($bestD,1))" }
    return "nearest-other=[$best] dist=$([Math]::Round($bestD,1))"
}
function Switch-View([string]$btnName, [string]$expectTitle, [string]$shape) {
    # $shape: 'wide' = Files rows, 'narrow' = thumbnail tiles. Waiting only
    # for a title match races the rerender (the old view's element still
    # matches); wait for the new geometry instead.
    $root = Get-Root
    if (-not (Invoke-ButtonByExactName $root $btnName)) { return "FAILED invoke [$btnName]" }
    $ok = Poll-FileCond 20 {
        $tile = Get-TileButtonByTitle $expectTitle
        if ($null -eq $tile) { return $false }
        $w = $tile.Current.BoundingRectangle.Width
        if ($shape -eq 'wide') { return ($w -ge 800) }
        return ($w -le 400)
    }
    $tileNow = Get-TileButtonByTitle $expectTitle
    $wNow = if ($tileNow) { [int]$tileNow.Current.BoundingRectangle.Width } else { -1 }
    return "invoked=[$btnName] shape=$shape tileW=$wNow ok=$ok"
}
function Set-DarkModeOnDisk([bool]$dark) {
    # Theme knob owned by the portable settings COPY (closed app only:
    # the app rewrites this file itself while running). The app reads
    # buttonSettings.darkMode.toggled at startup for the shell theme.
    $j = Get-Content $TestSettings -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($null -eq $j.buttonSettings.darkMode) { throw "settings copy has no buttonSettings.darkMode entry" }
    $j.buttonSettings.darkMode.toggled = $dark
    $text = $j | ConvertTo-Json -Depth 100
    [System.IO.File]::WriteAllText($TestSettings, $text, (New-Object System.Text.UTF8Encoding($false)))
    return "darkModeOnDisk=$(Get-SettingToggle $TestSettings 'darkMode')"
}
function Capture-MenuShot([string]$phase) {
    $tile = Get-TileButtonByTitle $script:TitleA
    if ($null -eq $tile) { return @{ Ok = $false; Dark = $null; Path = ''; Detail = "$phase tile-not-found" } }
    $openHow = Open-MenuOnTile $tile
    if (-not (Menu-IsOpen)) { return @{ Ok = $false; Dark = $null; Path = ''; Detail = "$phase $openHow" } }
    Ensure-Foreground
    Start-Sleep -Milliseconds 900
    $dark = [bool](Get-SettingToggle $TestSettings 'darkMode')
    $name = if ($dark) { 'task22-menu-dark.png' } else { 'task22-menu-light.png' }
    $path = Join-Path $UiDir $name
    Save-FullScreenshot $path
    $hdr = Get-MenuHeader
    $closed = Close-Menu
    return @{ Ok = $true; Dark = $dark; Path = $path; Detail = "$phase $openHow header=[$hdr] dark=$dark file=$name closed=$closed" }
}
function Test-RecycleBin([string]$fileName) {
    try {
        $shell = New-Object -ComObject Shell.Application
        $bin = $shell.Namespace(10)
        foreach ($item in $bin.Items()) { if ("$($item.Name)" -eq $fileName) { return $true } }
    } catch {}
    return $false
}
function Get-ImageMeanLuma([string]$path) {
    # Mean perceived luma over every 8th pixel: proves the dark capture
    # is actually dark rather than trusting the disk theme flag alone.
    $bmp = $null
    try {
        $bmp = [System.Drawing.Bitmap]::FromFile($path)
        $sum = 0.0; $count = 0
        for ($y = 0; $y -lt $bmp.Height; $y += 8) {
            for ($x = 0; $x -lt $bmp.Width; $x += 8) {
                $c = $bmp.GetPixel($x, $y)
                $sum += 0.2126 * $c.R + 0.7152 * $c.G + 0.0722 * $c.B
                $count += 1
            }
        }
        if ($count -eq 0) { return -1.0 }
        return [Math]::Round($sum / $count, 1)
    } catch {
        return -1.0
    } finally {
        if ($bmp) { $bmp.Dispose() }
    }
}

$pass = $false
$corePass = $false
$gateTheme = 'FAIL-DEAD'
$gateMenuOpen = 'FAIL-DEAD'
$gateFavorite = 'FAIL-DEAD'
$gateMultiHeader = 'FAIL-DEAD'
$gateTagBulk = 'FAIL-DEAD'
$gateDeleteCancel = 'FAIL-DEAD'
$gateDeleteOne = 'FAIL-DEAD'
$vcHubShaBefore = $null
$vcSettingsShaBefore = $null
$spikeShaBefore = @{}
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe (rebuild first)" }
    foreach ($f in @($VcHub, $VcSettings, $SpikeDir)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }
    $freeGB = [Math]::Round((Get-PSDrive C).Free / 1GB, 1)
    $note += "diskFreeGB=$freeGB vcHubPathUsed=$VcHub"

    # ---- spike listed/read only; SHAs asserted before/after ----
    $spikeMp4s = Assert-SpikeListing 'before'
    $designated = @($spikeMp4s | Where-Object { $_.Name -like 'Jeremy Zucker*' })
    if ($designated.Count -ne 1) { throw "designated spike copy (Jeremy Zucker) not uniquely found: count=$($designated.Count)" }
    $fileA = $designated[0]
    $fileB = @($spikeMp4s | Where-Object { $_.FullName -ne $fileA.FullName })[0]
    foreach ($m in $spikeMp4s) { $spikeShaBefore[$m.FullName] = (Get-FileHash $m.FullName -Algorithm SHA256).Hash }
    $note += "copyA=$($fileA.FullName) size=$($fileA.Length) copyB=$($fileB.FullName) size=$($fileB.Length)"

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"

    # ---- fresh temp source layout: BOTH copies FLAT in SrcDir ----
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
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash) darkMode0=$(Get-SettingToggle $TestSettings 'darkMode')"
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutFresh=$HubOut hubPath=$HubPath"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch + wizard import (task17 pattern) =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task22-00-launch.png')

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
    [void][Win32T22]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task22-01-wizard-filled.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $grid2 = $null
    for ($i = 0; $i -lt 240 -and $null -eq $grid2; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $grid2 = Test-TextPresent (Get-Root) $NeedleGrid2 } catch {}
    }
    $note += "gridAfterWizard=[$grid2]"
    if ($null -eq $grid2) { throw "grid with 2 items never appeared after wizard import" }
    $hubOkPoll = Poll-FileCond 60 {
        try {
            $j = Get-Content $HubPath -Raw -Encoding UTF8 | ConvertFrom-Json
            return (@($j.images).Count -eq 2)
        } catch { return $false }
    }
    $note += "diskHubImages2Poll=$hubOkPoll"
    if (-not $hubOkPoll) { throw "copy hub on disk does not hold 2 images after wizard import" }
    Save-FullScreenshot (Shot 'task22-02-grid2-after-wizard.png')
    $hubNow = (Read-JsonRetry $HubPath 20).Json
    if ($null -eq $hubNow) { throw "copy hub .vha2 not readable after wizard import" }
    $imgs = @($hubNow.images)
    $note += "diskImages=[$(@($imgs | ForEach-Object { "file=$($_.fileName) hash=$($_.hash) stars=$($_.stars)" }) -join '; ')]"
    $imgA = @($imgs | Where-Object { "$($_.fileName)" -like 'Jeremy Zucker*' })[0]
    $imgB = @($imgs | Where-Object { "$($_.fileName)" -notlike 'Jeremy Zucker*' })[0]
    if ($null -eq $imgA -or $null -eq $imgB) { throw "disk hub does not carry both expected images" }
    $script:HashA = "$($imgA.hash)"
    $script:HashB = "$($imgB.hash)"
    $script:TitleA = Get-HubTitle $imgA
    $script:TitleB = Get-HubTitle $imgB
    $imgBFileName = "$($imgB.fileName)"
    $note += "hashA=$script:HashA titleA=[$script:TitleA] hashB=$script:HashB titleB=[$script:TitleB] fileB=$imgBFileName"
    Log-Step 'wizard-import' 'PASS' "2 videos imported from flat temp source layout; hub on disk has 2 images"

    # ---- wait for the tile Buttons (aria-label titles) ----
    $tileReady = Poll-FileCond 30 { $null -ne (Get-TileButtonByTitle $script:TitleA) -and $null -ne (Get-TileButtonByTitle $script:TitleB) }
    $note += "tileButtonsReady=$tileReady"
    if (-not $tileReady) { $null = Dump-UIA 'tiles-not-ready'; throw "tile buttons (aria-label titles) not found in grid" }

    # ================= (1) Right-click opens the menu =================
    $tileA = Get-TileButtonByTitle $script:TitleA
    $open1 = Open-MenuOnTile $tileA
    $menuOpen = Menu-IsOpen
    $hdr1 = Get-MenuHeader
    $deleteSeen = $null
    if ($menuOpen) { $deleteSeen = Test-TextPresent (Get-Root) $MenuDelete }
    try { Save-FullScreenshot (Shot 'task22-03-menu-open.png') } catch {}
    $gateMenuOpen = if ($menuOpen -and ($null -ne $deleteSeen)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'right-click-menu' $gateMenuOpen "right-click tile A ($open1); menu open=$menuOpen header=[$hdr1]; 削除 text/entry seen=[$deleteSeen] (screenshot task22-03-menu-open.png)"
    if (-not $menuOpen) { $null = Dump-UIA 'menu-not-open'; throw "context menu did not open after right-click" }

    # ================= Theme screenshots: light + dark menu =================
    # Capture the menu under the CURRENT theme, then close the app and
    # relaunch it in the other theme (the theme is a startup shell value
    # read from the settings COPY; toggling it through the Settings UI is
    # not needed and the 'd' shortcut proved unreliable in this
    # environment). The argv hub path reopens the hub without a dialog.
    $closed1 = Close-Menu
    $cap1 = Capture-MenuShot 'capture-1'
    [void](Clean-Close 'launch1')
    $proc = $null
    Start-Sleep -Milliseconds 1500
    $wantDark = -not [bool]$cap1.Dark
    $themeHow = Set-DarkModeOnDisk $wantDark
    $l2 = Launch-App $HubPath; $proc = $l2.Proc; $script:CurProc = $proc
    $note += "launch2 hwnd=$($script:Hwnd) pid=$($proc.Id) theme=$themeHow"
    $tileReady2 = Poll-FileCond 60 { ($null -ne (Get-TileButtonByTitle $script:TitleA)) -and ($null -ne (Get-TileButtonByTitle $script:TitleB)) }
    $note += "launch2TilesReady=$tileReady2 gridTotal=$(Get-GridTotalNow)"
    if (-not $tileReady2) { throw "tiles not back after dark relaunch (argv hub open)" }
    $cap2 = Capture-MenuShot 'capture-2'
    # Luma proof: the disk flag alone could pass even if the app stopped
    # honoring darkMode (both shots light, still named light/dark). The
    # dark capture must be measurably darker than the light one.
    $lightPath = if ($cap1.Dark) { $cap2.Path } else { $cap1.Path }
    $darkPath = if ($cap1.Dark) { $cap1.Path } else { $cap2.Path }
    $lumaLight = if ($lightPath) { Get-ImageMeanLuma $lightPath } else { -1.0 }
    $lumaDark = if ($darkPath) { Get-ImageMeanLuma $darkPath } else { -1.0 }
    $lumaOk = ($lumaLight -ge 0) -and ($lumaDark -ge 0) -and (($lumaLight - $lumaDark) -gt 60) -and ($lumaDark -lt 120)
    $note += "themeLuma light=$lumaLight dark=$lumaDark diff=$([Math]::Round($lumaLight - $lumaDark,1)) ok=$lumaOk (dark<120 and light-dark>60)"
    $themesOk = $cap1.Ok -and $cap2.Ok -and ($null -ne $cap1.Dark) -and ($null -ne $cap2.Dark) -and ($cap1.Dark -ne $cap2.Dark) -and ($cap2.Dark -eq $wantDark) -and $lumaOk
    $gateTheme = if ($themesOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'theme-screenshots' $gateTheme "$($cap1.Detail); relaunch $themeHow; $($cap2.Detail); luma light=$lumaLight dark=$lumaDark diff=$([Math]::Round($lumaLight - $lumaDark,1)) ok=$lumaOk (dark<120 and light-dark>60); files task22-menu-light.png / task22-menu-dark.png in ui-redesign/"

    # ================= (2) Favorite toggle -> heart state =================
    $tileA2 = Get-TileButtonByTitle $script:TitleA
    $openFav = Open-MenuOnTile $tileA2
    $favClick = Click-MenuItem $MenuFavorite
    $favDisk = Poll-FileCond 20 {
        $im = Get-DiskImageByHash $script:HashA
        return ($null -ne $im -and $null -ne $im.PSObject.Properties['stars'] -and [double]$im.stars -eq 5.5)
    }
    $starsNow = Get-DiskFieldState $script:HashA 'stars'
    # Heart state in Files view: A lit (お気に入りを取り消す), B not.
    $viewFilesHow = Switch-View $BtnText $script:TitleA 'wide'
    $heartOnA = Test-HeartForTitle $script:TitleA $HeartOn
    $heartOffB = Test-HeartForTitle $script:TitleB $HeartOff
    $viewThumbHow = Switch-View $BtnThumb $script:TitleA 'narrow'
    # Reopen the menu: the favorite entry shows its check glyph when all target.
    $openChk = Open-MenuOnTile (Get-TileButtonByTitle $script:TitleA)
    $favBtnNames = @(Find-ButtonsByName (Get-Root) $MenuFavorite | ForEach-Object { try { "$($_.Current.Name)" } catch { '?' } })
    $closeChk = Close-Menu
    $gateFavorite = if ($favDisk -and $heartOnA.StartsWith('nearest-match') -and $heartOffB.StartsWith('nearest-match')) { 'PASS' } else { 'FAIL' }
    Log-Gate 'favorite-heart' $gateFavorite "menu on A ($openFav); clicked $MenuFavorite ($favClick); disk stars=$(Get-DiskFieldState $script:HashA 'stars') poll5.5=$favDisk; Files view ($viewFilesHow): row A heart lit=[$heartOnA] row B heart unlit=[$heartOffB]; back to thumbnail ($viewThumbHow); reopened menu ($openChk) favorite entry names=[$($favBtnNames -join '|')] (check glyph recorded, not required: UIA text concat is unreliable)"

    # ================= (3) Ctrl+click two tiles -> header 2件 =================
    # A plain click CLEARS the batch selection (home.rs click handler), so
    # the multiselect set is built with Ctrl+clicks only: plain click A for
    # focus/selection, then Ctrl+click A and Ctrl+click B toggles both in.
    $tileA3 = Get-TileButtonByTitle $script:TitleA
    $tileB3 = Get-TileButtonByTitle $script:TitleB
    if ($null -eq $tileA3 -or $null -eq $tileB3) { throw "tiles missing before multiselect leg" }
    $plainA = Click-ElementCenter $tileA3
    Start-Sleep -Milliseconds 600
    $ctrlA = Click-ElementWithVk (Get-TileButtonByTitle $script:TitleA) 0x11
    Start-Sleep -Milliseconds 500
    $ctrlB = Click-ElementWithVk (Get-TileButtonByTitle $script:TitleB) 0x11
    Start-Sleep -Milliseconds 700
    $open3 = Open-MenuOnTile (Get-TileButtonByTitle $script:TitleA)
    $hdr3 = Get-MenuHeader
    $multiOk = ($null -ne $hdr3) -and $hdr3.Contains($TwoItems)
    $gateMultiHeader = if ($multiOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'multiselect-header' $gateMultiHeader "plain click A ($plainA); Ctrl+click A ($ctrlA); Ctrl+click B ($ctrlB); right-click A ($open3); header=[$hdr3] expected contains [$TwoItems]"
    if (-not $multiOk) { $null = Dump-UIA 'multiselect-header-missing'; throw "menu header does not show [$TwoItems] after Ctrl+click multiselect" }

    # ================= (4) Add tag -> both items on disk =================
    $tagInput = Find-TagInput
    $tagHow = 'tag-input-not-found'
    if ($null -ne $tagInput) { $tagHow = Type-IntoElement $tagInput $TagName }
    else { $null = Dump-UIA 'tag-input-missing' }
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 600
    $tagDisk = Poll-FileCond 25 {
        $a = Get-DiskImageByHash $script:HashA
        $b = Get-DiskImageByHash $script:HashB
        return ($null -ne $a) -and ($null -ne $b) -and (Image-HasTag $a $TagName) -and (Image-HasTag $b $TagName)
    }
    $tagsA = (@(Get-ImageTags (Get-DiskImageByHash $script:HashA)) -join '|')
    $tagsB = (@(Get-ImageTags (Get-DiskImageByHash $script:HashB)) -join '|')
    $menuStillOpenAfterTag = Menu-IsOpen
    try { Save-FullScreenshot (Shot 'task22-04-tag-added.png') } catch {}
    $gateTagBulk = if (($null -ne $tagInput) -and $tagDisk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'tag-bulk-add' $gateTagBulk "typed [$TagName] into タグを追加 ($tagHow) + Enter; menu stays open=$menuStillOpenAfterTag; disk re-read: A tags=[$tagsA] B tags=[$tagsB] bothContain=$tagDisk (screenshot task22-04-tag-added.png)"

    # ================= (5) Delete -> cancel -> files intact =================
    $fileAPath = Join-Path $SrcDir "$($imgA.fileName)"
    $fileBPath = Join-Path $SrcDir $imgBFileName
    $existBefore5 = (Test-Path $fileAPath) -and (Test-Path $fileBPath)
    $delClick5 = Click-MenuItem $MenuDelete
    $cancelEl = Wait-DeleteModal 15
    $modalText = if ($null -ne $cancelEl) { Test-TextPresent (Get-Root) $ModalSuffix } else { $null }
    $cancelClick = if ($null -ne $cancelEl) { Click-ElementCenter $cancelEl } else { 'no-modal' }
    $modalGone = Poll-FileCond 10 { @(Find-ButtonsByNameExact (Get-Root) $BtnCancel).Count -eq 0 }
    $existAfter5 = (Test-Path $fileAPath) -and (Test-Path $fileBPath)
    try { Save-FullScreenshot (Shot 'task22-05-delete-cancelled.png') } catch {}
    $gateDeleteCancel = if (($null -ne $cancelEl) -and $modalGone -and $existBefore5 -and $existAfter5) { 'PASS' } else { 'FAIL' }
    Log-Gate 'delete-cancel' $gateDeleteCancel "menu 削除 ($delClick5) -> confirmation shown=$($null -ne $cancelEl) text=[$modalText]; キャンセル clicked ($cancelClick) modalGone=$modalGone; source files before=$existBefore5 after=$existAfter5 (both must stay True) (screenshot task22-05-delete-cancelled.png)"

    # ================= (6) Delete one item =================
    $tileB6 = Get-TileButtonByTitle $script:TitleB
    if ($null -eq $tileB6) { throw "tile B missing before delete-one leg" }
    $plainB = Click-ElementCenter $tileB6
    Start-Sleep -Milliseconds 700
    $open6 = Open-MenuOnTile (Get-TileButtonByTitle $script:TitleB)
    $hdr6 = Get-MenuHeader
    $singleOk = ($null -ne $hdr6) -and $hdr6.Contains($OneItem)
    $delClick6 = Click-MenuItem $MenuDelete
    $cancelEl6 = Wait-DeleteModal 15
    $modalText6 = if ($null -ne $cancelEl6) { Test-TextPresent (Get-Root) $ModalSuffix } else { $null }
    $confirmClick = if ($null -ne $cancelEl6) { Click-ButtonNear $BtnDeleteFile $cancelEl6 } else { 'no-modal' }
    $gridDropped = Wait-GridTotal 1 40
    # hub::save drops deleted elements from disk (app.rs file-deleted
    # comment), so the disk proof is the B entry disappearing, not a
    # `deleted: true` flag (which lives in memory only).
    $hubRemoved = Poll-FileCond 25 {
        $j = (Read-JsonRetry $HubPath 3).Json
        if ($null -eq $j) { return $false }
        return (@($j.images | Where-Object { "$($_.hash)" -eq $script:HashB }).Count -eq 0)
    }
    $hubImagesNow = try { @((Read-JsonRetry $HubPath 3).Json.images).Count } catch { -1 }
    $fileGone = Poll-FileCond 20 { -not (Test-Path $fileBPath) }
    $binHas = Test-RecycleBin $imgBFileName
    try { Save-FullScreenshot (Shot 'task22-06-deleted-one.png') } catch {}
    $gateDeleteOne = if ($singleOk -and ($null -ne $cancelEl6) -and $gridDropped -and $hubRemoved -and $fileGone) { 'PASS' } else { 'FAIL' }
    Log-Gate 'delete-one' $gateDeleteOne "plain click B ($plainB); right-click B ($open6) header=[$hdr6] single=[$singleOk]; 削除 ($delClick6) confirmation=[$modalText6]; confirm 削除 ($confirmClick); grid 2->1=$gridDropped (now $(Get-GridTotalNow)); disk B entry removed=$hubRemoved (images now $hubImagesNow of 2); source file gone=$fileGone recycleBinHas=$binHas (screenshot task22-06-deleted-one.png)"

    # ================= Clean close =================
    [void](Clean-Close 'launch2')
    $proc = $null
    $hubFinal = (Read-JsonRetry $HubPath 15).Json
    $note += "afterCloseDiskImages=$(if ($null -ne $hubFinal) { @($hubFinal.images).Count } else { 'unreadable' }) A=$(Get-DiskFieldState $script:HashA 'stars') BEntry=$(Get-DiskFieldState $script:HashB 'fileName')"
    Log-Step 'clean-close' 'PASS' "clean X exit after all legs"

    $allGates = @($gateTheme,$gateMenuOpen,$gateFavorite,$gateMultiHeader,$gateTagBulk,$gateDeleteCancel,$gateDeleteOne)
    $corePass = ($allGates -notcontains 'FAIL') -and ($allGates -notcontains 'FAIL-DEAD')
    $pass = $corePass
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task22-99-failure.png') }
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
    $guardOk = ($vcHubShaAfter -eq $vcHubShaBefore) -and ($vcSettingsShaAfter -eq $vcSettingsShaBefore)
    $note += "vcHubShaAfter=$vcHubShaAfter unchangedBefore=$($vcHubShaAfter -eq $vcHubShaBefore) vcSettingsShaAfter=$vcSettingsShaAfter unchangedBefore=$($vcSettingsShaAfter -eq $vcSettingsShaBefore)"
    $finalSpike = Assert-SpikeListing 'final'
    $spikeFinalOk = ($finalSpike.Count -eq 2) -and (Assert-SpikeShas 'final' $spikeShaBefore)
    $note += "spikeFinalOk=$spikeFinalOk"
} catch {
    $note += "guardAfterCheckFailed: $_"
}
if (-not $guardOk -or -not $spikeFinalOk) { $pass = $false }

$entry = [ordered]@{
    journey = 'task22-context-menu'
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
