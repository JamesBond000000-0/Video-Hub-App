# Task 16 (Phase 3 slice 8): GUI verification of folder synthetics +
# Files view on throwaway fixture COPIES.
#
# Fixture: a wizard-created hub from COPIES of the two designated
# dioxus-spike-videos mp4s placed in a fresh temp source layout:
#   root/A.mp4            (comethru copy)
#   sub/B.mp4             (the other copy)
#   sub/inner/A-copy.mp4  (comethru copy again)
# The spike folder itself is only LISTED and READ (copied); nothing
# is ever written there (listing + per-file SHA asserted
# before/after). The app runs against a fresh temp portable
# settings COPY via PORTABLE_EXECUTABLE_DIR. After the wizard
# import the copy hub inputDirs is asserted to be exactly the
# temp source dir (the script-made layout root).
#
# Settings COPY seeding (script-side JSON edit of the COPY file
# only, before launch, documented here and in every gate detail):
#   buttonSettings.showFolders.toggled = true
#   buttonSettings.sortOptionFolderSize.toggled = true
# (the latter gates the folderSize dropdown entries, which this
# build now has after the Slice 8 fix wave). appState.currentSort
# is deliberately NOT seeded: the folderSizeDesc and
# folderSizeAsc modes are activated by ACTUAL dropdown selection
# in the GUI (popup ListItem SelectionItem/click, with
# ValuePattern/keyboard fallbacks per the task15 precedent), and
# each leg asserts the persisted setting changed on disk plus
# the resulting stacked (Cy) row order flip.
#
# Journey (single launch, gates recorded PASS/FAIL honestly;
# infrastructure failures throw):
#   wizard hub -> Files view (toolbar button) root leg: A file
#   row + sub folder row (count 2 incl. inner, total size/duration
#   labels script-derived from disk), rendering total 2, count
#   text 3 items; click sub row -> sub leg: UP row first + B file
#   row + inner folder row (count 1 + totals), rendering total 3,
#   breadcrumb Home/sub chips; breadcrumb Home -> root leg again;
#   Thumbnail view: folder tile visible (badge count + caption,
#   screenshot); back to Files: ACTUAL dropdown selection of
#   folderSizeDesc (sub before A by Cy: folder count key 2 vs
#   files' -Infinity key, descending), then folderSizeAsc
#   contrast flip (A before sub by Cy); rows must stack
#   vertically full-width (layout gate: dy ~30px row height,
#   left-aligned; UP row Cy smallest inside sub);
#   showFolders OFF (toolbar toggle): flat list (all 3 files, no
#   folder rows); Filmstrip regression leg (same flex-column
#   container branch: titles stacked dy ~185px). Clean X exit;
#   disk re-read of the copy .vha2:
#   no element with cleanName '*FOLDER*' persisted; guarded
#   original SHAs asserted before/after.
# Originals guarded: the guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; the path
# used is logged) must keep SHA-256 2BBF4BD6...04B, and its
# portable/settings.json must stay 49386FF0...24F.
# Downloads\aniota is never opened or scanned.
# Evidence (JSONL + screenshots + UIA dumps) -> task16-out/
# (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnStats    = JP @(0x7D71,0x8A08)
$BtnHomeChip = JP @(0x30DB,0x30FC,0x30E0)   # breadcrumb root chip
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$BtnThumb    = JP @(0x30B5,0x30E0,0x30CD,0x30A4,0x30EB)
$BtnFiles    = JP @(0x30C6,0x30AD,0x30B9,0x30C8,0x8868,0x793A)
$BtnFilmstrip = JP @(0x30D5,0x30A3,0x30EB,0x30E0,0x30B9,0x30C8,0x30EA,0x30C3,0x30D7)
$SortFolderAscLabel  = JP @(0x52D5,0x753B,0x6570,0x20,0x25B2)
$SortFolderDescLabel = JP @(0x52D5,0x753B,0x6570,0x20,0x25BC)
$GlyphUp     = JP @(0x2303)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$MidDot      = [string][char]0xB7
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$KnownSettingsSha = '49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F'
$SpikeDir    = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubName     = 'dioxus task16 hub'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task16-out'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-task16-src'
$HubOut   = Join-Path $env:TEMP 'opencode\dioxus-task16-hub-out'
$HubPath  = Join-Path $HubOut "$HubName.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task16-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task16-folders-files-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT16 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T16 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT16 rect);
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
    $r = New-Object RECT16
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T16]::GetWindowRect($script:Hwnd, [ref]$r) }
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
function Element-Center($el) {
    $r = $el.Current.BoundingRectangle
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = $r.Width; H = $r.Height }
}
function Ensure-Foreground {
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([Win32T16]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T16]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T16]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T16]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T16]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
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
        if ($null -ne $dlg2) { [void][Win32T16]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
    $r = New-Object RECT16
    [void][Win32T16]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T16]::SetForegroundWindow($h)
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
    $visibleAtMax = [Win32T16]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T16]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T16]::SetForegroundWindow($h)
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
# ---- script-derived FolderItem label expectations (ports of
# statistics.rs format_file_size_mb / format_length_folder) ----
function Format-FileSizeMb([long]$bytes) {
    $rounded = [long][Math]::Round($bytes / 1048576.0, [MidpointRounding]::AwayFromZero)
    if ($rounded -gt 999000) { return "$rounded TB(overflow-unreachable)" }
    if ($rounded -gt 999) {
        $tenths = [long][Math]::Floor((($rounded * 10) / 1024.0) + 0.5)
        return "$([Math]::Floor($tenths / 10)).$($tenths % 10) GB"
    }
    return "$rounded MB"
}
function Format-LengthFolder([double]$secs) {
    $d = [Math]::Floor($secs / 86400.0)
    $h = [Math]::Floor($secs / 3600.0)
    $m = ([Math]::Floor($secs / 60.0) % 60)
    if ($d -gt 3) { return "$d+ days" }
    if ($h -gt 24) { return "$h hr" }
    if ($h -ne 0) { return "$h hr $($m.ToString('00')) min" }
    if ($m -ne 0) { return "$m min" }
    return "<1 min"
}
# ---- grid / text observation helpers ----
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
function Get-RenderingTextNow {
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            $n = $el.Current.Name
            if ($n -and $n -match '^\d+-\d+ / \d+') { return "$n" }
        } catch {}
    }
    return '(none)'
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
function Get-TextsNow {
    # All ControlType.Text elements with non-empty rect, sorted
    # Y then X. Files-view spans are small (10-12px font), so no
    # minimum-size filter beyond non-degenerate rects.
    $root = Get-Root
    if ($null -eq $root) { return @() }
    $out = @()
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
            $n = $el.Current.Name
            if ([string]::IsNullOrEmpty($n)) { continue }
            $r = $el.Current.BoundingRectangle
            if ($r.Width -lt 1 -or $r.Height -lt 1) { continue }
            $out += [pscustomobject]@{ Name = $n; X = [int]$r.X; Y = [int]$r.Y; W = [int]$r.Width; H = [int]$r.Height; Cx = [int]($r.X + $r.Width / 2); Cy = [int]($r.Y + $r.Height / 2) }
        } catch {}
    }
    return @($out | Sort-Object Y, X)
}
function Find-TextExact($name) {
    return @(Get-TextsNow | Where-Object { $_.Name -eq $name })
}
function Get-RowBand($anchor, [int]$tol = 12) {
    if ($null -eq $anchor) { return @() }
    return @(Get-TextsNow | Where-Object { [Math]::Abs($_.Cy - $anchor.Cy) -le $tol })
}
function Band-ContainsExact($anchor, [string]$name) {
    foreach ($t in (Get-RowBand $anchor)) { if ($t.Name -eq $name) { return $t } }
    return $null
}
function Poll-UiCond([int]$seconds, [scriptblock]$pred) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { if (& $pred) { return $true } } catch {}
        Start-Sleep -Milliseconds 600
    }
    return $false
}
# ---- sort combo helpers (task15 precedent, labels only) ----
function Find-SortCombo {
    foreach ($el in (Get-ElementsByType (Get-Root) 'ControlType.ComboBox')) {
        try { if ($el.Current.Name -eq 'sort') { return $el } } catch {}
    }
    return $null
}
function Get-SortOptionLabels {
    # Expand the sort combo, read popup ListItem names from the
    # app tree or the app's own-process popup windows (task15
    # run-1 pollution fix), collapse. $null when not exposed.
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
function Select-SortOptionByLabel([string]$label, [string]$setting) {
    # ACTUAL dropdown selection (task15 multi-strategy precedent):
    # P1 expand popup + SelectionItem.Select (else click) on the
    # ListItem with the exact label; P2 combo ValuePattern
    # SetValue(setting); P3 focus + HOME/DOWNxidx/ENTER using the
    # observed popup label index. Success is verified by the
    # persisted appState.currentSort on the settings COPY disk
    # file (polled), never assumed.
    $tried = @()
    $labels = @()
    $combo = Find-SortCombo
    if ($null -eq $combo) { return "combo-not-found label=[$label] setting=$setting" }
    try {
        $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
        Start-Sleep -Milliseconds 1000
        $foundItem = $null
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
            if (Poll-FileCond 6 { (Get-CurrentSortSetting) -eq $setting }) {
                return "how=popup tried=$($tried -join '|') label=[$label] setting=$setting labels=$($labels -join '|')"
            }
        } else { $tried += 'expand-noitem' }
        try { [System.Windows.Forms.SendKeys]::SendWait('{ESC}') } catch {}
        Start-Sleep -Milliseconds 400
    } catch { $tried += 'expand-err' }
    try {
        $combo = Find-SortCombo
        $combo.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($setting)
        Start-Sleep -Milliseconds 800
        $tried += 'valuepattern'
        if (Poll-FileCond 6 { (Get-CurrentSortSetting) -eq $setting }) {
            return "how=valuepattern tried=$($tried -join '|') label=[$label] setting=$setting labels=$($labels -join '|')"
        }
    } catch { $tried += 'valuepattern-err' }
    $idx = -1
    if ($labels.Count -ge 1) { $idx = [array]::IndexOf([string[]]$labels, $label) }
    if ($idx -lt 0) { return "all-failed tried=$($tried -join '|') label=[$label] setting=$setting labels=$($labels -join '|')" }
    try {
        $combo = Find-SortCombo
        $combo.SetFocus()
        Start-Sleep -Milliseconds 400
        Send-SelectKeys $idx
        $tried += "focus-keys(downs=$idx)"
        if (Poll-FileCond 6 { (Get-CurrentSortSetting) -eq $setting }) {
            return "how=focus-keys tried=$($tried -join '|') label=[$label] setting=$setting labels=$($labels -join '|')"
        }
    } catch { $tried += 'focus-keys-err' }
    return "all-failed tried=$($tried -join '|') label=[$label] setting=$setting labels=$($labels -join '|')"
}

$pass = $false
$corePass = $false
$gateInputDirs = 'FAIL-DEAD'
$gateRoot = 'FAIL-DEAD'
$gateSub = 'FAIL-DEAD'
$gateBreadcrumbHome = 'FAIL-DEAD'
$gateThumbnail = 'FAIL-DEAD'
$gateLayout = 'FAIL-DEAD'
$gateSortDesc = 'FAIL-DEAD'
$gateSortAsc = 'FAIL-DEAD'
$gateFlat = 'FAIL-DEAD'
$gateFilmstrip = 'FAIL-DEAD'
$gateNoPersist = 'FAIL-DEAD'
$gateGuards = 'FAIL-DEAD'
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
    $comethruFile = $designated[0]
    $otherFile = @($spikeMp4s | Where-Object { $_.FullName -ne $comethruFile.FullName })[0]
    foreach ($m in $spikeMp4s) { $spikeShaBefore[$m.FullName] = (Get-FileHash $m.FullName -Algorithm SHA256).Hash }
    $note += "comethruCopy=$($comethruFile.FullName) size=$($comethruFile.Length) sha=$($spikeShaBefore[$comethruFile.FullName])"
    $note += "otherCopy=$($otherFile.FullName) size=$($otherFile.Length) sha=$($spikeShaBefore[$otherFile.FullName])"

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF...04B value BEFORE journey (asserted)" }
    if ($vcSettingsShaBefore -ne $KnownSettingsSha) { throw "guarded settings SHA differs from known 49386FF0...24F value BEFORE journey (asserted)" }

    # ---- fresh temp source layout: root/A.mp4 (comethru copy),
    #      sub/B.mp4 (other copy), sub/inner/A-copy.mp4 (comethru copy) ----
    if (Test-Path $SrcDir) { Remove-Item $SrcDir -Recurse -Force }
    New-Item -ItemType Directory -Path (Join-Path $SrcDir 'sub\inner') -Force | Out-Null
    Copy-Item $comethruFile.FullName (Join-Path $SrcDir 'A.mp4')
    Copy-Item $otherFile.FullName (Join-Path $SrcDir 'sub\B.mp4')
    Copy-Item $comethruFile.FullName (Join-Path $SrcDir 'sub\inner\A-copy.mp4')
    $srcListing = @(
        (Get-ChildItem $SrcDir -File | ForEach-Object { "root:$($_.Name)($($_.Length))" })
        (Get-ChildItem (Join-Path $SrcDir 'sub') -File | ForEach-Object { "sub:$($_.Name)($($_.Length))" })
        (Get-ChildItem (Join-Path $SrcDir 'sub\inner') -File | ForEach-Object { "sub/inner:$($_.Name)($($_.Length))" })
    )
    $note += "tempSrc=$SrcDir files=$($srcListing -join '|')"
    if (-not (Assert-SpikeShas 'after-copy' $spikeShaBefore)) { throw "spike mp4 SHA changed during temp copy (forbidden)" }
    Log-Step 'spike-layout' 'PASS' "temp source layout root/A.mp4=comethru copy, sub/B.mp4=other copy, sub/inner/A-copy.mp4=comethru copy; spike originals untouched (listing 2 mp4s, SHAs unchanged)"

    # Fresh portable settings COPY (app never touches the original),
    # seeded script-side (COPY file only): showFolders=true,
    # sortOptionFolderSize=true (see header; currentSort is NOT
    # seeded - the sort legs select via the actual dropdown).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $seedJson = Get-Content $TestSettings -Raw | ConvertFrom-Json
    if ($null -eq $seedJson.buttonSettings) {
        $seedJson | Add-Member -NotePropertyName buttonSettings -NotePropertyValue ([pscustomobject]@{})
    }
    $sfProp = $seedJson.buttonSettings.PSObject.Properties['showFolders']
    if ($null -eq $sfProp) {
        $seedJson.buttonSettings | Add-Member -NotePropertyName showFolders -NotePropertyValue ([pscustomobject]@{ toggled = $true })
    } else {
        $seedJson.buttonSettings.showFolders.toggled = $true
    }
    $sofProp = $seedJson.buttonSettings.PSObject.Properties['sortOptionFolderSize']
    if ($null -eq $sofProp) {
        $seedJson.buttonSettings | Add-Member -NotePropertyName sortOptionFolderSize -NotePropertyValue ([pscustomobject]@{ toggled = $true })
    } else {
        $seedJson.buttonSettings.sortOptionFolderSize.toggled = $true
    }
    $seedText = $seedJson | ConvertTo-Json -Depth 20
    [System.IO.File]::WriteAllText($TestSettings, $seedText, (New-Object System.Text.UTF8Encoding $false))
    $seedCheckSf = Get-SettingToggle $TestSettings 'showFolders'
    $seedCheckSof = Get-SettingToggle $TestSettings 'sortOptionFolderSize'
    $seedCheckSort = Get-CurrentSortSetting
    $note += "tempSettingsCopySeeded showFolders=$seedCheckSf sortOptionFolderSize=$seedCheckSof startingCurrentSort=$seedCheckSort (COPY only; currentSort NOT seeded, sort legs use actual dropdown; seededSha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash))"
    if ($seedCheckSf -ne $true) { throw "settings COPY seeding failed: showFolders not true on disk" }
    if ($seedCheckSof -ne $true) { throw "settings COPY seeding failed: sortOptionFolderSize not true on disk" }
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutFresh=$HubOut hubPath=$HubPath"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch: wizard import =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task16-00-launch.png')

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
    [void][Win32T16]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task16-01-wizard-filled.png') } catch {}
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    # Disk hub must hold exactly the 3 imported videos (debounced save).
    $hubOkPoll = Poll-FileCond 240 {
        try {
            $j = Get-Content $HubPath -Raw | ConvertFrom-Json
            return (@($j.images).Count -eq 3)
        } catch { return $false }
    }
    $note += "diskHubImages3Poll=$hubOkPoll"
    if (-not $hubOkPoll) { throw "copy hub on disk does not hold 3 images after wizard import" }
    Save-FullScreenshot (Shot 'task16-02-grid-after-wizard.png')
    $hubNow = (Read-JsonRetry $HubPath 20).Json
    if ($null -eq $hubNow) { throw "copy hub .vha2 not readable after wizard import" }
    $imgs = @($hubNow.images)
    $imgDesc = @($imgs | ForEach-Object { "file=$($_.fileName) size=$($_.fileSize) partial=[$($_.partialPath)] clean=[$($_.cleanName)] dur=$($_.duration)" })
    $note += "diskImages=[$($imgDesc -join '; ')]"
    # inputDirs asserted EXACTLY the script-made temp source dir.
    $dirProps = @($hubNow.inputDirs.PSObject.Properties)
    $p0 = if ($dirProps.Count -ge 1) { "$($dirProps[0].Value.path)" } else { '' }
    $inputDirsOk = ($dirProps.Count -eq 1) -and ($p0.TrimEnd('\') -eq $SrcDir.TrimEnd('\'))
    $gateInputDirs = if ($inputDirsOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'hub-inputdirs-exact' $gateInputDirs "copy hub inputDirs count=$($dirProps.Count) path0=[$p0] expectedExact=[$SrcDir] (temp source layout root; asserted post-create before legs)"
    Log-Step 'wizard-import' 'PASS' "3 videos imported from temp source layout (root/A.mp4, sub/B.mp4, sub/inner/A-copy.mp4)"
    $imgA  = @($imgs | Where-Object { "$($_.partialPath)" -eq '/' })[0]
    $imgB  = @($imgs | Where-Object { "$($_.partialPath)" -eq '/sub' })[0]
    $imgAc = @($imgs | Where-Object { "$($_.partialPath)" -eq '/sub/inner' })[0]
    if ($null -eq $imgA -or $null -eq $imgB -or $null -eq $imgAc) { throw "disk hub does not carry all 3 expected images (partials: $(($imgs | ForEach-Object { $_.partialPath }) -join '|'))" }
    $titleA  = Get-HubTitle $imgA
    $titleB  = Get-HubTitle $imgB
    $titleAc = Get-HubTitle $imgAc
    $subCount = '2'; $innerCount = '1'
    $subSizeLabel   = Format-FileSizeMb ([long]$imgB.fileSize + [long]$imgAc.fileSize)
    $subDurLabel    = Format-LengthFolder ([double]$imgB.duration + [double]$imgAc.duration)
    $innerSizeLabel = Format-FileSizeMb ([long]$imgAc.fileSize)
    $innerDurLabel  = Format-LengthFolder ([double]$imgAc.duration)
    $note += "expectations titleA=[$titleA] titleB=[$titleB] titleAc=[$titleAc] subTotals=size=[$subSizeLabel] dur=[$subDurLabel] innerTotals=size=[$innerSizeLabel] dur=[$innerDurLabel] startingSort=$(Get-CurrentSortSetting) seededShowFolders=$(Get-SettingToggle $TestSettings 'showFolders') seededSortOptionFolderSize=$(Get-SettingToggle $TestSettings 'sortOptionFolderSize')"

    # ================= Files view: ROOT leg =================
    # Toolbar button (text-view label); Ctrl+6 dispatches the same
    # action but the toolbar Invoke path is the deterministic one.
    $filesInvoked = Invoke-ButtonByName (Get-Root) $BtnFiles
    $note += "filesViewInvoked=$filesInvoked"
    if (-not $filesInvoked) { throw "Files view toolbar button not invoked" }
    $rootLegOk = Poll-UiCond 30 {
        $tA = @(Find-TextExact $titleA)
        $tSub = @(Find-TextExact 'sub')
        if ($tA.Count -lt 1 -or $tSub.Count -lt 1) { return $false }
        $band = Get-RowBand $tSub[0]
        $hasCount = @($band | Where-Object { $_.Name -eq $subCount }).Count -ge 1
        $hasSize = @($band | Where-Object { $_.Name -eq $subSizeLabel }).Count -ge 1
        $hasDur = @($band | Where-Object { $_.Name -eq $subDurLabel }).Count -ge 1
        return ($hasCount -and $hasSize -and $hasDur -and ((Get-GridTotalNow) -eq 2))
    }
    $subAnchorR = @(Find-TextExact 'sub')
    $rootBandDetail = if ($subAnchorR.Count -ge 1) { (@(Get-RowBand $subAnchorR[0]) | ForEach-Object { "[$($_.Name)]@$($_.Cx),$($_.Cy)" }) -join ' ' } else { '(sub anchor missing)' }
    $rootCountText = Get-CountTextNow
    $note += "rootLegOk=$rootLegOk rendering=[$(Get-RenderingTextNow)] countText=$rootCountText subBand=[$rootBandDetail]"
    if (-not $rootLegOk) { $null = Dump-UIA 'files-root-timeout' }
    try { Save-FullScreenshot (Shot 'task16-03-files-root.png') } catch {}
    $gateRoot = if ($rootLegOk -and ($rootCountText -eq 3)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'files-root-leg' $gateRoot "Files view: A file row title=[$titleA] present=$($null -ne @(Find-TextExact $titleA)) + sub folder row count=[$subCount] totals size=[$subSizeLabel] dur=[$subDurLabel] in row band=[$rootBandDetail]; rendering=[$(Get-RenderingTextNow)] countText=[$rootCountText items] expected rendering total 2 / count 3 (screenshot task16-03-files-root.png)"
    # Row-layout gate (fix wave): Angular Files rows stack vertically,
    # one full-width row per line at the 30px virtualizer row height.
    # PASS requires (a) anchor dy >= 25 (approx the 30px row height,
    # allowing text-center variance) AND (b) left-aligned anchors
    # (|subX - aX| <= 48; the two row kinds have different leading
    # spans - resolution vs marker+count - so exact X equality is
    # not expected, but the pre-fix side-by-side tiling had dy~0
    # and X differing by hundreds). Order gates below assert Cy
    # (stacked) order as primary.
    $aAnchorR = @(Find-TextExact $titleA)
    $layoutStacked = $false
    $layoutDetail = 'anchors missing'
    if ($subAnchorR.Count -ge 1 -and $aAnchorR.Count -ge 1) {
        $dy = [Math]::Abs($aAnchorR[0].Cy - $subAnchorR[0].Cy)
        $dxLeft = [Math]::Abs($subAnchorR[0].X - $aAnchorR[0].X)
        $layoutStacked = ($dy -ge 25) -and ($dxLeft -le 48)
        $layoutDetail = "subCy=$($subAnchorR[0].Cy) aCy=$($aAnchorR[0].Cy) dy=$dy subX=$($subAnchorR[0].X) aX=$($aAnchorR[0].X) dxLeft=$dxLeft subCx=$($subAnchorR[0].Cx) aCx=$($aAnchorR[0].Cx)"
    }
    $gateLayout = if ($layoutStacked) { 'PASS' } else { 'FAIL' }
    Log-Gate 'files-row-layout' $gateLayout "expected stacked vertical full-width rows (dy >= 25 approx 30px row height AND left-aligned |dxLeft| <= 48); observed $layoutDetail (screenshots task16-03-files-root.png, task16-04-files-sub.png, task16-07-files-sort-desc.png; UIA rects in notes). Pre-fix defect was dy~0 with Cx hundreds apart (rows tiled side-by-side); order gates assert Cy-primary stacked order."

    # ================= Enter sub: UP + B + inner leg =================
    $subAnchor = @(Find-TextExact 'sub')
    if ($subAnchor.Count -lt 1) { throw "sub folder row anchor missing before enter-sub click" }
    # Find-TextExact returns rect snapshots (not live UIA elements),
    # so click the anchor center directly: the folder row div's
    # onclick receives the bubbled click from the name span.
    Mouse-Click $subAnchor[0].Cx $subAnchor[0].Cy
    $clickHow = "mouse=$($subAnchor[0].Cx),$($subAnchor[0].Cy)"
    $note += "enterSubClick=$clickHow anchor=sub@$($subAnchor[0].Cx),$($subAnchor[0].Cy)"
    $subLegOk = Poll-UiCond 30 {
        $up = @(Find-TextExact $GlyphUp)
        $tB = @(Find-TextExact $titleB)
        $tIn = @(Find-TextExact 'inner')
        if ($up.Count -lt 1 -or $tB.Count -lt 1 -or $tIn.Count -lt 1) { return $false }
        # UP first in stacked row order (fix wave): Cy-primary -
        # the UP row's Cy must be the smallest (above B and inner).
        if (-not ($up[0].Cy -lt $tB[0].Cy -and $up[0].Cy -lt $tIn[0].Cy)) { return $false }
        $band = Get-RowBand $tIn[0]
        $hasCount = @($band | Where-Object { $_.Name -eq $innerCount }).Count -ge 1
        $hasSize = @($band | Where-Object { $_.Name -eq $innerSizeLabel }).Count -ge 1
        $hasDur = @($band | Where-Object { $_.Name -eq $innerDurLabel }).Count -ge 1
        return ($hasCount -and $hasSize -and $hasDur -and ((Get-GridTotalNow) -eq 3))
    }
    $upA = @(Find-TextExact $GlyphUp); $bA = @(Find-TextExact $titleB); $inA = @(Find-TextExact 'inner')
    $innerBandDetail = if ($inA.Count -ge 1) { (@(Get-RowBand $inA[0]) | ForEach-Object { "[$($_.Name)]@$($_.Cx),$($_.Cy)" }) -join ' ' } else { '(inner anchor missing)' }
    $homeBtns = @(Find-ButtonsByName (Get-Root) $BtnHomeChip)
    $crumbSubBtns = @(Find-ButtonsByName (Get-Root) 'sub')
    $note += "subLegOk=$subLegOk rendering=[$(Get-RenderingTextNow)] upCx=$(if($upA.Count-ge 1){$upA[0].Cx}else{'-1'}) bCx=$(if($bA.Count-ge 1){$bA[0].Cx}else{'-1'}) innerCx=$(if($inA.Count-ge 1){$inA[0].Cx}else{'-1'}) upCy=$(if($upA.Count-ge 1){$upA[0].Cy}else{'-1'}) innerBand=[$innerBandDetail] homeButtons=$($homeBtns.Count) crumbSubButtons=$($crumbSubBtns.Count)"
    if (-not $subLegOk) { $null = Dump-UIA 'files-sub-timeout' }
    try { Save-FullScreenshot (Shot 'task16-04-files-sub.png') } catch {}
    $gateSub = if ($subLegOk -and ($homeBtns.Count -ge 1) -and ($crumbSubBtns.Count -ge 1)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'files-sub-leg' $gateSub "inside sub: UP row first in stacked row order, Cy-primary (glyph Cy=$(if($upA.Count-ge 1){$upA[0].Cy}else{'missing'}) < inner Cy=$(if($inA.Count-ge 1){$inA[0].Cy}else{'missing'}) and < B Cy=$(if($bA.Count-ge 1){$bA[0].Cy}else{'missing'}); Cx recorded for evidence up=$(if($upA.Count-ge 1){$upA[0].Cx}else{'missing'}) inner=$(if($inA.Count-ge 1){$inA[0].Cx}else{'missing'}) B=$(if($bA.Count-ge 1){$bA[0].Cx}else{'missing'})) + B file row title=[$titleB] + inner folder row count=[$innerCount] totals size=[$innerSizeLabel] dur=[$innerDurLabel] band=[$innerBandDetail]; rendering=[$(Get-RenderingTextNow)] expected total 3; breadcrumb Home buttons=$($homeBtns.Count) sub chip buttons=$($crumbSubBtns.Count) (screenshot task16-04-files-sub.png)"

    # ================= Breadcrumb Home returns to root =================
    $homeInvoked = Invoke-ButtonByName (Get-Root) $BtnHomeChip
    $note += "breadcrumbHomeInvoked=$homeInvoked"
    $homeOk = Poll-UiCond 30 {
        $tA = @(Find-TextExact $titleA)
        $tSub = @(Find-TextExact 'sub')
        if ($tA.Count -lt 1 -or $tSub.Count -lt 1) { return $false }
        return ((Get-GridTotalNow) -eq 2)
    }
    $note += "breadcrumbHomeOk=$homeOk rendering=[$(Get-RenderingTextNow)]"
    if (-not $homeOk) { $null = Dump-UIA 'breadcrumb-home-timeout' }
    try { Save-FullScreenshot (Shot 'task16-05-breadcrumb-home.png') } catch {}
    $gateBreadcrumbHome = if ($homeInvoked -and $homeOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'breadcrumb-home' $gateBreadcrumbHome "Home chip invoked=$homeInvoked; root leg restored (A + sub present, rendering=[$(Get-RenderingTextNow)] expected total 2) ok=$homeOk (screenshot task16-05-breadcrumb-home.png)"

    # ================= Thumbnail view: folder tile =================
    $thumbInvoked = Invoke-ButtonByName (Get-Root) $BtnThumb
    $note += "thumbnailInvoked=$thumbInvoked"
    $thumbOk = Poll-UiCond 30 {
        $tSub = @(Find-TextExact 'sub')
        $tA = @(Find-TextExact $titleA)
        if ($tSub.Count -lt 1 -or $tA.Count -lt 1) { return $false }
        $badge2 = @(Find-TextExact $subCount)
        if ($badge2.Count -lt 1) { return $false }
        $cap = @(Get-TextsNow | Where-Object { $_.Name -like "*$MidDot*" -and ($_.Name -like '*MB*' -or $_.Name -like '*MiB*') })
        return ($cap.Count -ge 1 -and ((Get-GridTotalNow) -eq 2))
    }
    $capTexts = @((Get-TextsNow | Where-Object { $_.Name -like "*$MidDot*" }) | ForEach-Object { $_.Name })
    $note += "thumbnailOk=$thumbOk rendering=[$(Get-RenderingTextNow)] captions=[$($capTexts -join '|')]"
    if (-not $thumbOk) { $null = Dump-UIA 'thumbnail-timeout' }
    try { Save-FullScreenshot (Shot 'task16-06-thumbnail-folder.png') } catch {}
    $gateThumbnail = if ($thumbInvoked -and $thumbOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'thumbnail-folder-tile' $gateThumbnail "Thumbnail view invoked=$thumbInvoked; folder tile visible: sub caption present, count badge=[$subCount] present, duration-size captions=[$($capTexts -join '|')], rendering=[$(Get-RenderingTextNow)] expected total 2 (screenshot task16-06-thumbnail-folder.png)"

    # ================= folderSizeDesc via ACTUAL dropdown (Files, root) =================
    $filesInvoked2 = Invoke-ButtonByName (Get-Root) $BtnFiles
    $note += "filesViewInvoked2=$filesInvoked2"
    $sortLabelList = Get-SortOptionLabels
    $sortLabelText = if ($null -eq $sortLabelList) { '(labels-not-exposed)' } else { ($sortLabelList -join '|') }
    $note += "sortPopupLabels=[$sortLabelText] currentSortDiskBeforeSelect=$(Get-CurrentSortSetting)"
    $sortLabelDescOk = ($null -ne $sortLabelList) -and (@($sortLabelList | Where-Object { $_ -eq $SortFolderDescLabel }).Count -ge 1)
    $sortLabelAscOk = ($null -ne $sortLabelList) -and (@($sortLabelList | Where-Object { $_ -eq $SortFolderAscLabel }).Count -ge 1)
    $descSelectHow = Select-SortOptionByLabel $SortFolderDescLabel 'folderSizeDesc'
    $note += "folderSizeDescSelect=[$descSelectHow] currentSortDisk=$(Get-CurrentSortSetting)"
    $orderOk = $false
    $subCxSort = -1; $aCxSort = -1; $subCySort = -1; $aCySort = -1
    for ($i = 0; $i -lt 40 -and -not $orderOk; $i++) {
        try {
            $tSub = @(Find-TextExact 'sub')
            $tA = @(Find-TextExact $titleA)
            if ($tSub.Count -ge 1 -and $tA.Count -ge 1) {
                $subCxSort = $tSub[0].Cx; $aCxSort = $tA[0].Cx
                $subCySort = $tSub[0].Cy; $aCySort = $tA[0].Cy
                $band = Get-RowBand $tSub[0]
                $hasCount = @($band | Where-Object { $_.Name -eq $subCount }).Count -ge 1
                # Stacked order (fix wave), Cy-primary: descending
                # folder-size puts the sub folder row above A.
                if (($subCySort -lt $aCySort) -and $hasCount -and ((Get-GridTotalNow) -eq 2)) { $orderOk = $true }
            }
        } catch {}
        if (-not $orderOk) { Start-Sleep -Milliseconds 500 }
    }
    if (-not $orderOk) { $null = Dump-UIA 'sort-desc-timeout' }
    try { Save-FullScreenshot (Shot 'task16-07-files-sort-desc.png') } catch {}
    $sortSettingOk = ((Get-CurrentSortSetting) -eq 'folderSizeDesc')
    $gateSortDesc = if ($filesInvoked2 -and $orderOk -and $sortSettingOk -and $sortLabelDescOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'foldersize-desc-order' $gateSortDesc "Files root stacked order: sub Cy=$subCySort < A Cy=$aCySort (Cy-primary; folder count key=2 vs file -Infinity key, descending => folder first; Cx sub=$subCxSort A=$aCxSort recorded) ok=$orderOk; ACTUAL dropdown selection of [$SortFolderDescLabel] how=[$descSelectHow] popupLabelPresent=$sortLabelDescOk labels=[$sortLabelText]; persisted currentSort=folderSizeDesc=$sortSettingOk (selected in GUI, NOT seeded); rendering=[$(Get-RenderingTextNow)] (screenshot task16-07-files-sort-desc.png)"

    # ================= folderSizeAsc contrast flip via ACTUAL dropdown =================
    $ascSelectHow = Select-SortOptionByLabel $SortFolderAscLabel 'folderSizeAsc'
    $note += "folderSizeAscSelect=[$ascSelectHow] currentSortDisk=$(Get-CurrentSortSetting)"
    $ascOrderOk = $false
    $subCyAsc = -1; $aCyAsc = -1; $subCxAsc = -1; $aCxAsc = -1
    for ($i = 0; $i -lt 40 -and -not $ascOrderOk; $i++) {
        try {
            $tSub = @(Find-TextExact 'sub')
            $tA = @(Find-TextExact $titleA)
            if ($tSub.Count -ge 1 -and $tA.Count -ge 1) {
                $subCxAsc = $tSub[0].Cx; $aCxAsc = $tA[0].Cx
                $subCyAsc = $tSub[0].Cy; $aCyAsc = $tA[0].Cy
                $band = Get-RowBand $tSub[0]
                $hasCount = @($band | Where-Object { $_.Name -eq $subCount }).Count -ge 1
                # Ascending flip vs the Desc leg: the file (-Infinity
                # key) now sorts above the folder (count 2).
                if (($aCyAsc -lt $subCyAsc) -and $hasCount -and ((Get-GridTotalNow) -eq 2)) { $ascOrderOk = $true }
            }
        } catch {}
        if (-not $ascOrderOk) { Start-Sleep -Milliseconds 500 }
    }
    if (-not $ascOrderOk) { $null = Dump-UIA 'sort-asc-timeout' }
    try { Save-FullScreenshot (Shot 'task16-08-files-sort-asc.png') } catch {}
    $ascSettingOk = ((Get-CurrentSortSetting) -eq 'folderSizeAsc')
    $gateSortAsc = if ($ascOrderOk -and $ascSettingOk -and $sortLabelAscOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'foldersize-asc-order' $gateSortAsc "Files root stacked order flipped vs Desc leg: A Cy=$aCyAsc < sub Cy=$subCyAsc (Cy-primary contrast; file -Infinity key ascending first, folder count key=2 second; Cx sub=$subCxAsc A=$aCxAsc recorded) ok=$ascOrderOk; ACTUAL dropdown selection of [$SortFolderAscLabel] how=[$ascSelectHow] popupLabelPresent=$sortLabelAscOk; persisted currentSort=folderSizeAsc=$ascSettingOk (selected in GUI, NOT seeded); rendering=[$(Get-RenderingTextNow)] (screenshot task16-08-files-sort-asc.png)"

    # ================= showFolders OFF: flat list =================
    $sfInvoked = Invoke-ButtonByName (Get-Root) 'showFolders'
    $note += "showFoldersToggleInvoked=$sfInvoked"
    $sfDiskOff = Poll-FileCond 20 { (Get-SettingToggle $TestSettings 'showFolders') -eq $false }
    $note += "showFoldersDiskOff=$sfDiskOff"
    $flatOk = Poll-UiCond 30 {
        $tA = @(Find-TextExact $titleA); $tB = @(Find-TextExact $titleB); $tAc = @(Find-TextExact $titleAc)
        if ($tA.Count -lt 1 -or $tB.Count -lt 1 -or $tAc.Count -lt 1) { return $false }
        if (@(Find-TextExact 'sub').Count -ge 1) { return $false }
        if (@(Find-TextExact 'inner').Count -ge 1) { return $false }
        return ((Get-GridTotalNow) -eq 3)
    }
    $note += "flatOk=$flatOk rendering=[$(Get-RenderingTextNow)] subExactCount=$(@(Find-TextExact 'sub').Count) innerExactCount=$(@(Find-TextExact 'inner').Count)"
    if (-not $flatOk) { $null = Dump-UIA 'flat-timeout' }
    try { Save-FullScreenshot (Shot 'task16-09-flat-no-folders.png') } catch {}
    $gateFlat = if ($sfInvoked -and $sfDiskOff -and $flatOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'showfolders-off-flat' $gateFlat "toolbar showFolders toggle invoked=$sfInvoked persisted OFF on settings COPY=$sfDiskOff; flat list: titles A=[$titleA] B=[$titleB] A-copy=[$titleAc] all present, folder rows absent (sub exact=$(@(Find-TextExact 'sub').Count), inner exact=$(@(Find-TextExact 'inner').Count)); rendering=[$(Get-RenderingTextNow)] expected total 3 (screenshot task16-09-flat-no-folders.png)"

    # ================= Filmstrip regression (same flex-column container) =================
    $filmInvoked = Invoke-ButtonByName (Get-Root) $BtnFilmstrip
    $note += "filmstripInvoked=$filmInvoked"
    $filmOk = $false
    $filmDy = -1; $filmDx = -1; $filmDetail = 'anchors missing'
    for ($i = 0; $i -lt 40 -and -not $filmOk; $i++) {
        try {
            $anchors = @()
            foreach ($tt in @($titleA, $titleB, $titleAc)) {
                $m = @(Find-TextExact $tt)
                if ($m.Count -ge 1) { $anchors += $m[0] }
            }
            if ($anchors.Count -eq 3 -and ((Get-GridTotalNow) -eq 3)) {
                $sortedFilm = @($anchors | Sort-Object Cy)
                $filmDy = $sortedFilm[1].Cy - $sortedFilm[0].Cy
                $filmDx = [Math]::Abs($sortedFilm[1].X - $sortedFilm[0].X)
                $filmDetail = "top1=[$($sortedFilm[0].Name)]@$($sortedFilm[0].Cx),$($sortedFilm[0].Cy) top2=[$($sortedFilm[1].Name)]@$($sortedFilm[1].Cx),$($sortedFilm[1].Cy) dy=$filmDy dxLeft=$filmDx thirdCy=$($sortedFilm[2].Cy)"
                # Stacked at the 185px virtualizer row height (allow
                # text-center variance): dy >= 150, left-aligned.
                if (($filmDy -ge 150) -and ($filmDx -le 48)) { $filmOk = $true }
            }
        } catch {}
        if (-not $filmOk) { Start-Sleep -Milliseconds 500 }
    }
    $note += "filmstripOk=$filmOk rendering=[$(Get-RenderingTextNow)] $filmDetail"
    if (-not $filmOk) { $null = Dump-UIA 'filmstrip-timeout' }
    try { Save-FullScreenshot (Shot 'task16-10-filmstrip-stacked.png') } catch {}
    $gateFilmstrip = if ($filmInvoked -and $filmOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'filmstrip-stacked-rows' $gateFilmstrip "Filmstrip view invoked=$filmInvoked shares the Filmstrip|Files flex-column container branch; all 3 titles stacked (dy >= 150 approx 185px row height AND |dxLeft| <= 48): $filmDetail ok=$filmOk; rendering=[$(Get-RenderingTextNow)] expected total 3 (screenshot task16-10-filmstrip-stacked.png)"

    # ================= Clean close =================
    [void](Clean-Close 'launch1')
    $proc = $null
    Log-Step 'clean-close' 'PASS' "clean X exit after all legs"

    # ================= Disk re-read: no *FOLDER* persisted =================
    $hubFinal = (Read-JsonRetry $HubPath 15).Json
    if ($null -eq $hubFinal) { throw "copy hub .vha2 not readable after close" }
    $finalImgs = @($hubFinal.images)
    $folderClean = @($finalImgs | Where-Object { "$($_.cleanName)" -like '*FOLDER*' })
    $folderFile = @($finalImgs | Where-Object { "$($_.fileName)" -like '*FOLDER*' })
    $finalCleanNames = (@($finalImgs | ForEach-Object { $_.cleanName }) -join '|')
    $finalPartials = (@($finalImgs | ForEach-Object { $_.partialPath }) -join '|')
    $note += "afterCloseDiskImages=$($finalImgs.Count) folderCleanNameCount=$($folderClean.Count) folderFileNameCount=$($folderFile.Count) cleanNames=[$finalCleanNames] partials=[$finalPartials]"
    $gateNoPersist = if (($finalImgs.Count -eq 3) -and ($folderClean.Count -eq 0)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'no-folder-persisted' $gateNoPersist "disk re-read copy .vha2 after close: images=$($finalImgs.Count) (expected 3), elements with cleanName like *FOLDER*=$($folderClean.Count) (expected 0; fileName *FOLDER* count=$($folderFile.Count) informational)"

    # ================= SHA guards =================
    $vcHubShaAfter = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaAfter = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $spikeAfterOk = (Assert-SpikeListing 'final').Count -eq 2 -and (Assert-SpikeShas 'final' $spikeShaBefore)
    $guardOkNow = ($vcHubShaAfter -eq $KnownHubSha) -and ($vcSettingsShaAfter -eq $KnownSettingsSha) -and ($vcSettingsShaAfter -eq $vcSettingsShaBefore) -and $spikeAfterOk
    $note += "vcHubShaAfter=$vcHubShaAfter vcSettingsShaAfter=$vcSettingsShaAfter spikeAfterOk=$spikeAfterOk"
    $gateGuards = if ($guardOkNow) { 'PASS' } else { 'FAIL' }
    Log-Gate 'sha-guards' $gateGuards "guarded hub ($VcHub) SHA unchanged=$($vcHubShaAfter -eq $KnownHubSha); guarded settings SHA unchanged=$($vcSettingsShaAfter -eq $KnownSettingsSha) and == before=$($vcSettingsShaAfter -eq $vcSettingsShaBefore); spike listing 2 mp4s + SHAs unchanged=$spikeAfterOk"

    $allGates = @($gateInputDirs,$gateRoot,$gateLayout,$gateSub,$gateBreadcrumbHome,$gateThumbnail,$gateSortDesc,$gateSortAsc,$gateFlat,$gateFilmstrip,$gateNoPersist,$gateGuards)
    $corePass = ($allGates -notcontains 'FAIL') -and ($allGates -notcontains 'FAIL-DEAD')
    $pass = $corePass
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task16-99-failure.png') }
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
    $finalSpike = Assert-SpikeListing 'final2'
    $spikeFinalOk = ($finalSpike.Count -eq 2) -and (Assert-SpikeShas 'final2' $spikeShaBefore)
    $note += "spikeFinalOk=$spikeFinalOk"
} catch {
    $note += "guardAfterCheckFailed: $_"
}
if (-not $guardOk -or -not $spikeFinalOk) { $pass = $false }

$entry = [ordered]@{
    journey = 'task16-folders-files'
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
