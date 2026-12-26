# Task 23 (playlists plan, Task 6): GUI verification of the cross-hub
# playlists feature end to end.
#
# Fixture: task17-metadata.ps1's pattern - a wizard-created throwaway
# hub from COPIES of the two designated dioxus-spike-videos mp4s placed
# FLAT in a fresh temp source dir. The spike folder itself is only
# LISTED and READ (copied); listing + per-file SHA asserted
# before/after. A SECOND hub (cross-hub leg) is imported the same way
# from a one-video copy into its own output dir, so it has its own
# hubPath, asset folder and thumbnail store. The app runs against a
# fresh temp portable settings COPY via PORTABLE_EXECUTABLE_DIR (the
# repo's gate norm: the user's real settings/hub are never written).
# The real %APPDATA%\video-hub-app-2\playlists.json is captured
# (existence + SHA-256) before any preflight check, backed up and
# hash-verified before the app runs, and the finally verifies it
# byte-identical - it never writes, restores over or removes the real
# file (portable mode cannot touch it).
#
# Journey (single run, all gates recorded PASS/FAIL honestly;
# infrastructure failures throw). Every persisted claim is verified by
# RE-READING the portable playlists.json from disk:
#   (1) right-click tile A -> menu shows the playlist section
#       (プレイリストに追加… + ＋ 新規作成).
#   (2) ＋ 新規作成 -> disk: 1 playlist, 1 item = A (hash, absolute
#       path, kind video, hubPath = the open hub).
#   (3) open the panel -> the row shows 「1本」(UIA text) and disk has
#       1 item.
#   (4) pin -> disk pinned=true and the button flips to ピン留めを解除.
#   (5) light screenshot of the panel detail (1 row) -> clean close ->
#       hub 2 imported -> darkMode flipped in the settings COPY ->
#       relaunch with hub 2 as argv.
#   (6) CROSS-HUB: add one video C from hub 2's context menu -> the same
#       playlist now holds A (hub 1) and C (hub 2): disk hubPaths differ,
#       both per-hub thumbnail copies exist, and the panel detail shows
#       both rows.
#   (7) dark screenshot of the panel detail; mean luma asserted
#       (dark < 120, light - dark > 60) so a run that ignored darkMode
#       cannot pass.
#   (8) reorder (↓ on the first row) -> disk order [C, A].
#   (9) ▶ -> playlist-play.pls written beside playlists.json and lists
#       the two files in the reordered order, both hubs mixed (a cmd
#       stub is the preferred player so no real media player opens).
#   (10) remove one item (✕) -> disk 1 item and BOTH media files still
#       exist.
#   (11) delete the playlist (🗑 -> confirmation mentions the videos are
#       kept -> 削除) -> disk 0 playlists and BOTH media files still
#       exist.
# Clean X exit; guarded fixture SHAs asserted before/after.
# Evidence (JSONL + journey screenshots + UIA dumps) -> task23-out/
# (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

# Japanese labels as codepoints (never depend on the console codepage).
$BtnOpenHub    = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)                    # ハブを開く
$BtnWizard     = JP @(0x65B0,0x898F,0x30CF,0x30D6)                            # 新規ハブ
$BtnSettings   = JP @(0x8A2D,0x5B9A)                                          # 設定
$BtnPersons    = JP @(0x4EBA,0x7269)                                          # 人物
$BtnStats      = JP @(0x7D71,0x8A08)                                          # 統計
$BtnBackHome   = JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)               # ホームに戻る
$AriaHubName   = JP @(0x30CF,0x30D6,0x540D)                                   # ハブ名
$BtnSelect     = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)       # フォルダを選択
$BtnChange     = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)       # フォルダを変更
$BtnCreate     = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)                     # ハブを作成
$BtnPlaylists  = JP @(0x30D7,0x30EC,0x30A4,0x30EA,0x30B9,0x30C8)              # プレイリスト
$MenuAddHeader = JP @(0x30D7,0x30EC,0x30A4,0x30EA,0x30B9,0x30C8,0x306B,0x8FFD,0x52A0) # プレイリストに追加
$MenuNew       = JP @(0x65B0,0x898F,0x4F5C,0x6210)                            # 新規作成
$LblPin        = JP @(0x30D4,0x30F3,0x7559,0x3081)                             # ピン留め
$LblUnpin      = JP @(0x30D4,0x30F3,0x7559,0x3081,0x3092,0x89E3,0x9664)        # ピン留めを解除
$LblDelete     = JP @(0x524A,0x9664)                                          # 削除
$BtnBack       = JP @(0x4E00,0x89A7,0x3078)                                   # 一覧へ
$BtnPlay       = JP @(0x518D,0x751F)                                          # 再生
$LblDown       = JP @(0x4E0B,0x3078,0x79FB,0x52D5)                             # 下へ移動
$LblRemove     = JP @(0x30D7,0x30EC,0x30A4,0x30EA,0x30B9,0x30C8,0x304B,0x3089,0x5916,0x3059) # プレイリストから外す
$BtnCancel     = JP @(0x30AD,0x30E3,0x30F3,0x30BB,0x30EB)                     # キャンセル
$ConfirmKeep   = JP @(0x52D5,0x753B,0x30D5,0x30A1,0x30A4,0x30EB,0x306F,0x524A,0x9664,0x3055,0x308C,0x307E,0x305B,0x3093) # 動画ファイルは削除されません
$OneItemCount  = "1$(JP @(0x672C))"                                           # 1本
$TwoItemCount  = "2$(JP @(0x672C))"                                           # 2本
$NeedleGridHub1 = '0-2 / 2'
$NeedleGridHub2 = '0-1 / 1'

$SpikeDir     = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$HubName      = 'dioxus task23 hub'
$HubName2     = 'dioxus task23 hub2'
$WindowTitle  = 'Video Hub App 3'
$PlaylistName = $BtnPlaylists  # default unique_name("") name of the created playlist

$AppDir       = Split-Path $PSScriptRoot -Parent
$Exe          = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir       = Join-Path $PSScriptRoot 'task23-out'
$UiDir        = Join-Path $PSScriptRoot 'ui-redesign'
$SrcDir       = Join-Path $env:TEMP 'opencode\dioxus-task23-src'
$SrcDir2      = Join-Path $env:TEMP 'opencode\dioxus-task23-src2'
$HubOut       = Join-Path $env:TEMP 'opencode\dioxus-task23-hub-out'
$HubOut2      = Join-Path $env:TEMP 'opencode\dioxus-task23-hub-out2'
$HubPath      = Join-Path $HubOut "$HubName.vha2"
$HubPath2     = Join-Path $HubOut2 "$HubName2.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task23-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$PlaylistsPath = Join-Path $Portable 'playlists.json'
$PlsPath       = Join-Path $Portable 'playlist-play.pls'
$RealPlaylists = Join-Path $env:APPDATA 'video-hub-app-2\playlists.json'
$RealSettings  = Join-Path $env:APPDATA 'video-hub-app-2\settings.json'
$RealBackup    = Join-Path $OutDir 'real-playlists.json.bak'
$ResultsJsonl  = Join-Path $OutDir 'task23-playlists-results.jsonl'
$LightPng     = Join-Path $UiDir 'task23-playlists-light.png'
$DarkPng      = Join-Path $UiDir 'task23-playlists-dark.png'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
New-Item -ItemType Directory -Force -Path $UiDir | Out-Null
if ($SrcDir -match 'aniota') { throw "src dir must never be aniota: $SrcDir" }
if ($SpikeDir -match 'aniota') { throw "spike dir must never be aniota: $SpikeDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT23 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T23 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT23 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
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
    $r = New-Object RECT23
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T23]::GetWindowRect($script:Hwnd, [ref]$r) }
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
    return @($out | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
}
function Find-ButtonsByNameExact($root, [string]$name) {
    $out = @()
    foreach ($b in (Get-Buttons $root)) {
        try { if ($b.Current.Name -eq $name) { $out += $b } } catch {}
    }
    return @($out | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
}
function Element-Center($el) {
    $r = $el.Current.BoundingRectangle
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = $r.Width; H = $r.Height }
}
function Ensure-Foreground {
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([Win32T23]::GetForegroundWindow() -ne $script:Hwnd) {
            [void][Win32T23]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T23]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    [Win32T23]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T23]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Mouse-RightClick([int]$x, [int]$y) {
    Ensure-Foreground
    Mouse-Move $x $y
    Start-Sleep -Milliseconds 150
    [Win32T23]::mouse_event(0x0008, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 100
    [Win32T23]::mouse_event(0x0010, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
}
function Click-ElementCenter($el) {
    $c = Element-Center $el
    Mouse-Click $c.X $c.Y
    return "click=$($c.X),$($c.Y)"
}
function Invoke-Or-Click($el) {
    # Prefer the UIA Invoke pattern for plain buttons (no mouse race with
    # a rerender); fall back to a real click when the pattern is absent.
    try {
        Invoke-Element $el
        return 'invokepattern'
    } catch {
        return (Click-ElementCenter $el)
    }
}
function Retry-Leg([int]$attempts, [scriptblock]$action, [scriptblock]$done) {
    # One click can be lost to a rerender (observed once on the delete
    # confirm): run the action, poll the disk, retry until it lands. The
    # action scriptblocks are written to be idempotent (they check the
    # current state first), so a retry can never undo a landed step.
    $details = @()
    for ($attempt = 1; $attempt -le $attempts; $attempt++) {
        try { $details += (& $action) } catch { $details += "action-error=$_" }
        if (Poll-FileCond 6 $done) { return @{ Ok = $true; Detail = "attempt=$attempt details=[$($details -join '; ')]" } }
    }
    return @{ Ok = $false; Detail = "FAILED attempts=$attempts details=[$($details -join '; ')]" }
}
function Scroll-IntoView($el) {
    try {
        $el.GetCurrentPattern([System.Windows.Automation.ScrollItemPattern]::Pattern).ScrollIntoView()
        return "scrolled"
    } catch { return "scroll-nopattern" }
}
function Invoke-Element($el) {
    $el.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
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
function Find-TextMatching($root, [string]$expected) {
    # Text element whose rendered name matches $expected (exact, or a
    # prefix when the UI truncates long titles with an ellipsis).
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.ControlType.ProgrammaticName -ne 'ControlType.Text') { continue }
            $n = "$($el.Current.Name)"
            if ($n -and (Title-Matches $n $expected)) { return $n }
        } catch {}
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
        if ($null -ne $dlg2) { [void][Win32T23]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
    $r = New-Object RECT23
    [void][Win32T23]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T23]::SetForegroundWindow($h)
    $ready = $false
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            $root = Get-Root
            $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
            $ready = ($names -contains $BtnOpenHub) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings) -and ($names -contains $BtnPersons) -and ($names -contains $BtnStats)
        } catch {}
    }
    if (-not $ready) { throw "header buttons not ready" }
    # Visibility first (stored HWND + IsWindowVisible), only then
    # maximize: never ShowWindow before visibility is confirmed.
    $visibleAtMax = [Win32T23]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T23]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T23]::SetForegroundWindow($h)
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
function New-HubViaWizard([string]$name, [string]$sourceDir, [string]$outputDir, [string]$gridNeedle, [int]$expectImages) {
    # task17/task22 wizard flow, parameterized so the gate can build a
    # second hub later in the same session (cross-hub leg).
    $hubPath = Join-Path $outputDir "$name.vha2"
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked ($name)" }
    Start-Sleep -Milliseconds 1200
    $root = Get-Root
    $setHow = Set-EditValue $root $AriaHubName $name
    Start-Sleep -Milliseconds 600
    $root = Get-Root
    # The source row shows 選択 when empty and 変更 when a previous wizard
    # left a path behind, so accept either (the source row is the topmost).
    $selectButtons = @(Find-ButtonsByName $root $BtnSelect)
    $changeBefore = @(Find-ButtonsByName $root $BtnChange)
    $sourceInvoked = $false
    if ($selectButtons.Count -ge 1) {
        $sortedSel = @($selectButtons | Sort-Object { $_.Current.BoundingRectangle.Y })
        $null = Scroll-IntoView $sortedSel[0]
        Start-Sleep -Milliseconds 300
        $sortedSel[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $sourceInvoked = $true
    } elseif ($changeBefore.Count -ge 1) {
        $sortedChg = @($changeBefore | Sort-Object { $_.Current.BoundingRectangle.Y })
        $null = Scroll-IntoView $sortedChg[0]
        Start-Sleep -Milliseconds 300
        $sortedChg[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $sourceInvoked = $true
    }
    if (-not $sourceInvoked) { throw "source folder button not found ($name)" }
    Start-Sleep -Milliseconds 1800
    $pick1 = Pick-FolderViaDialog $sourceDir
    Start-Sleep -Milliseconds 1500
    $srcText = Wait-Text (Get-Root) $sourceDir 10
    if ($null -eq $srcText) { throw "source path not shown after folder pick ($name)" }
    $root = Get-Root
    $changeButtons = @(Find-ButtonsByName $root $BtnChange)
    $outputInvoked = $false
    if ($changeButtons.Count -ge 1) {
        $sortedDesc = @($changeButtons | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending)
        $sortedDesc[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $outputInvoked = $true
    } elseif (Invoke-ButtonByName $root $BtnSelect) { $outputInvoked = $true }
    if (-not $outputInvoked) { throw "output folder button not invoked ($name)" }
    Start-Sleep -Milliseconds 1800
    $pick2 = Pick-FolderViaDialog $outputDir
    Start-Sleep -Milliseconds 1500
    $outText = Test-TextPresent (Get-Root) $outputDir
    if ($null -eq $outText) { throw "output path not shown after folder pick ($name)" }
    $createEnabled = $false
    foreach ($b in (Get-Buttons (Get-Root))) { try { if ($b.Current.Name -eq $BtnCreate) { $createEnabled = [bool]$b.Current.IsEnabled } } catch {} }
    if (-not $createEnabled) { throw "Create button not enabled after fill ($name)" }
    [void][Win32T23]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked ($name)" }
    $grid = $null
    for ($i = 0; $i -lt 240 -and $null -eq $grid; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $grid = Test-TextPresent (Get-Root) $gridNeedle } catch {}
    }
    if ($null -eq $grid) { throw "grid [$gridNeedle] never appeared after wizard import ($name)" }
    $imagesPoll = Poll-FileCond 60 {
        try {
            $j = Get-Content $hubPath -Raw -Encoding UTF8 | ConvertFrom-Json
            return (@($j.images).Count -eq $expectImages)
        } catch { return $false }
    }
    if (-not $imagesPoll) { throw "copy hub on disk does not hold $expectImages images after wizard import ($name)" }
    return "name=$name hubNameSet=$setHow sourcePick=$pick1 outputPick=$pick2 grid=[$grid] diskImages=$expectImages hub=$hubPath"
}
function Read-JsonRetry([string]$path, [int]$retrySec = 10) {
    $deadline = (Get-Date).AddSeconds($retrySec)
    $lastErr = $null
    while ($true) {
        try {
            # Open with read/write/delete sharing: the app saves atomically
            # (write .tmp, rename over the file), and a plain read handle
            # without Delete share could make that rename fail.
            $fs = [System.IO.File]::Open($path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
            try {
                $reader = New-Object System.IO.StreamReader($fs, [System.Text.Encoding]::UTF8)
                $text = $reader.ReadToEnd()
            } finally {
                if ($reader) { $reader.Dispose() }
                $fs.Dispose()
            }
            $json = $text | ConvertFrom-Json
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
function Get-MenuElement {
    foreach ($m in @(Get-ElementsByType (Get-Root) 'ControlType.Menu')) { return $m }
    return $null
}
function Menu-IsOpen { return ($null -ne (Get-MenuElement)) }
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
function Find-ButtonsInMenu([string]$needle) {
    $menu = Get-MenuElement
    if ($null -eq $menu) { return @() }
    $out = @()
    try {
        foreach ($el in $menu.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) {
            try {
                if ($el.Current.ControlType.ProgrammaticName -eq 'ControlType.Button' -and "$($el.Current.Name)".Contains($needle)) { $out += $el }
            } catch {}
        }
    } catch {}
    return @($out | Sort-Object { $_.Current.BoundingRectangle.Y })
}
function Click-MenuItemInMenu([string]$needle) {
    for ($tryN = 1; $tryN -le 6; $tryN++) {
        $btns = @(Find-ButtonsInMenu $needle)
        if ($btns.Count -ge 1) {
            $how = Click-ElementCenter $btns[0]
            Start-Sleep -Milliseconds 700
            return "clicked=$how count=$($btns.Count)"
        }
        Start-Sleep -Milliseconds 400
    }
    return "FAILED no-menu-button [$needle]"
}
# ---- playlists disk helpers ----
function Read-Playlists {
    if (-not (Test-Path $PlaylistsPath)) { return $null }
    return (Read-JsonRetry $PlaylistsPath 5).Json
}
function Get-FirstPlaylist {
    $file = Read-Playlists
    if ($null -eq $file) { return $null }
    $items = @($file.playlists)
    if ($items.Count -lt 1) { return $null }
    return $items[0]
}
function Get-PlaylistItemPaths {
    $pl = Get-FirstPlaylist
    if ($null -eq $pl) { return @() }
    return @(@($pl.items) | ForEach-Object { "$($_.path)" })
}
function Wait-PlaylistPaths([string[]]$expected, [int]$seconds) {
    return Poll-FileCond $seconds {
        $now = @(Get-PlaylistItemPaths)
        if ($now.Count -ne $expected.Count) { return $false }
        for ($i = 0; $i -lt $now.Count; $i++) { if ($now[$i] -ne $expected[$i]) { return $false } }
        return $true
    }
}
function Get-PlsLines {
    if (-not (Test-Path $PlsPath)) { return $null }
    return @(Get-Content $PlsPath -Encoding UTF8)
}
# ---- panel helpers ----
function Get-ToolbarPlaylistButton {
    # Home now carries two exact プレイリスト buttons: the header screen
    # nav and the toolbar popover toggle below it. The popover is opened by
    # the bottommost match.
    $matches = @(Find-ButtonsByNameExact (Get-Root) $BtnPlaylists)
    if ($matches.Count -eq 0) { return $null }
    return @($matches | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending)[0]
}
function Open-Panel {
    # Click the Home toolbar playlist button (the header screen button has
    # the same name) until a panel row (pin button) is visible; a lost click
    # means the panel was still closed, so retrying the click is safe.
    $details = @()
    for ($attempt = 1; $attempt -le 4; $attempt++) {
        $btn = Get-ToolbarPlaylistButton
        if ($null -eq $btn) { return @{ Ok = $false; Detail = 'FAILED no toolbar playlist button' } }
        $how = Click-ElementCenter $btn
        $opened = Poll-FileCond 8 { $null -ne (Get-PanelPinButton) }
        $details += "$how opened=$opened"
        if ($opened) { return @{ Ok = $true; Detail = "attempt=$attempt $($details -join '; ')" } }
    }
    return @{ Ok = $false; Detail = "FAILED attempts=4 $($details -join '; ')" }
}
function Close-Panel {
    Ensure-Foreground
    [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
    $closed = Poll-FileCond 5 {
        (@(Find-ButtonsByNameExact (Get-Root) $LblPin).Count -eq 0) -and
        (@(Find-ButtonsByNameExact (Get-Root) $LblUnpin).Count -eq 0) -and
        (@(Find-ButtonsByNameExact (Get-Root) $BtnPlay).Count -eq 0)
    }
    if (-not $closed) {
        $btn = Get-ToolbarPlaylistButton
        if ($null -ne $btn) { $null = Click-ElementCenter $btn }
        $closed = Poll-FileCond 5 { @(Find-ButtonsByNameExact (Get-Root) $LblPin).Count -eq 0 }
    }
    return $closed
}
function Get-PanelPinButton {
    $pin = @(Find-ButtonsByNameExact (Get-Root) $LblPin)
    if ($pin.Count -ge 1) { return $pin[0] }
    $unpin = @(Find-ButtonsByNameExact (Get-Root) $LblUnpin)
    if ($unpin.Count -ge 1) { return $unpin[0] }
    return $null
}
function Open-PlaylistDetail {
    $details = @()
    for ($attempt = 1; $attempt -le 4; $attempt++) {
        $pin = Get-PanelPinButton
        if ($null -eq $pin) { return @{ Ok = $false; Detail = 'FAILED no pin button in panel' } }
        $r = $pin.Current.BoundingRectangle
        # Click the row body (name area) right of the pin; the row's own
        # onclick opens the detail (task5 harness position).
        $x = [int]($r.Right + 50); $y = [int]($r.Y + $r.Height / 2)
        Mouse-Click $x $y
        $opened = Poll-FileCond 8 { $null -ne (Test-TextPresent (Get-Root) $BtnBack) }
        $details += "click=$x,$y opened=$opened"
        if ($opened) { return @{ Ok = $true; Detail = "attempt=$attempt $($details -join '; ')" } }
    }
    return @{ Ok = $false; Detail = "FAILED attempts=4 $($details -join '; ')" }
}
function Get-PanelButtonsSorted([string]$name) {
    return @(Find-ButtonsByNameExact (Get-Root) $name | Sort-Object { $_.Current.BoundingRectangle.Y })
}
# ---- settings (portable COPY only, app closed) ----
function Write-SettingsCopy($json) {
    $text = $json | ConvertTo-Json -Depth 100
    [System.IO.File]::WriteAllText($TestSettings, $text, (New-Object System.Text.UTF8Encoding($false)))
}
function Set-DarkModeOnDisk([bool]$dark) {
    # Theme knob owned by the portable settings COPY (closed app only:
    # the app rewrites this file itself while running). The app reads
    # buttonSettings.darkMode.toggled at startup for the shell theme.
    $j = Get-Content $TestSettings -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($null -eq $j.buttonSettings.darkMode) { throw "settings copy has no buttonSettings.darkMode entry" }
    $j.buttonSettings.darkMode.toggled = $dark
    Write-SettingsCopy $j
    return "darkModeOnDisk=$(Get-SettingToggle $TestSettings 'darkMode')"
}
function Set-PreferredPlayerOnDisk {
    # A harmless cmd stub as the preferred player: ▶ still writes the
    # real .pls first, but no media player window opens during the gate.
    $cmd = Join-Path $env:SystemRoot 'System32\cmd.exe'
    $j = Get-Content $TestSettings -Raw -Encoding UTF8 | ConvertFrom-Json
    if ($null -eq $j.appState) { throw "settings copy has no appState" }
    $j.appState.preferredVideoPlayer = $cmd
    $j.appState.videoPlayerArgs = '/c exit 0'
    Write-SettingsCopy $j
    $back = Get-Content $TestSettings -Raw -Encoding UTF8 | ConvertFrom-Json
    return "player=[$($back.appState.preferredVideoPlayer)] args=[$($back.appState.videoPlayerArgs)]"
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
function Assert-SpikeListing([string]$when) {
    $files = @(Get-ChildItem $SpikeDir -File)
    $mp4s = @($files | Where-Object { $_.Extension -eq '.mp4' })
    $jpgs = @($files | Where-Object { $_.Extension -in '.jpg','.jpeg' })
    $script:note += "spikeListing-$when files=$($files.Count) mp4s=$($mp4s.Count) jpgs=$($jpgs.Count)"
    if ($mp4s.Count -ne 2 -or $jpgs.Count -ne 0) {
        throw "spike folder listing changed ($when): mp4s=$($mp4s.Count) jpgs=$($jpgs.Count) (must stay exactly 2 mp4s + 0 jpg)"
    }
    return $mp4s
}
function Assert-SpikeShas([string]$when, $beforeMap) {
    $ok = $true
    foreach ($k in $beforeMap.Keys) {
        $now = (Get-FileHash $k -Algorithm SHA256).Hash
        $script:note += "spikeSha-$when path=$k unchanged=$($now -eq $beforeMap[$k])"
        if ($now -ne $beforeMap[$k]) { $ok = $false }
    }
    return $ok
}

$pass = $false
$corePass = $false
$realRestoreOk = $false
$realBackupOk = $false
$realTouched = $false
$guardOk = $false
$spikeFinalOk = $false
$gateMenuSection = 'FAIL-DEAD'
$gateCreateAdd   = 'FAIL-DEAD'
$gatePanelCount  = 'FAIL-DEAD'
$gatePin         = 'FAIL-DEAD'
$gateSecondAdd   = 'FAIL-DEAD'
$gateCrossHub    = 'FAIL-DEAD'
$gateLightShot   = 'FAIL-DEAD'
$gateDarkShot    = 'FAIL-DEAD'
$gateReorder     = 'FAIL-DEAD'
$gatePlayPls     = 'FAIL-DEAD'
$gateRemoveOne   = 'FAIL-DEAD'
$gateDeletePl   = 'FAIL-DEAD'
$gateConfigGuard = 'FAIL-DEAD'
$vcHubShaBefore = $null
$vcSettingsShaBefore = $null
$realPlaylistsShaBefore = 'ABSENT'
$realSettingsShaBefore = 'ABSENT'
$realPlaylistsExisted = $false
$spikeShaBefore = @{}
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR

# ---- real APPDATA config: existence + hash captured BEFORE any preflight
# throw (a missing exe/fixture must never make the finally believe the real
# file was absent). The backup is verified here, before the app runs. The
# app under test runs in portable mode, so $realTouched stays false and the
# finally never writes (or removes) anything at the real path.
$realPlaylistsExisted = Test-Path $RealPlaylists
if ($realPlaylistsExisted) {
    $realPlaylistsShaBefore = (Get-FileHash $RealPlaylists -Algorithm SHA256).Hash
    try {
        Copy-Item $RealPlaylists $RealBackup -Force -ErrorAction Stop
    } catch {
        throw "real playlists.json backup failed (aborting before the app runs): $_"
    }
    if (-not (Test-Path $RealBackup)) { throw "real playlists.json backup missing: $RealBackup" }
    $backupSha = (Get-FileHash $RealBackup -Algorithm SHA256).Hash
    if ($backupSha -ne $realPlaylistsShaBefore) { throw "real playlists.json backup hash mismatch: $backupSha vs $realPlaylistsShaBefore" }
    $realBackupOk = $true
}
if (Test-Path $RealSettings) { $realSettingsShaBefore = (Get-FileHash $RealSettings -Algorithm SHA256).Hash }
$note += "realPlaylistsPath=$RealPlaylists existed=$realPlaylistsExisted shaBefore=$realPlaylistsShaBefore backupOk=$realBackupOk realSettingsShaBefore=$realSettingsShaBefore"

try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe (rebuild first)" }
    foreach ($f in @($VcHub, $VcSettings, $SpikeDir)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }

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
    # Second source dir for the second hub: ONE video copy.
    if (Test-Path $SrcDir2) { Remove-Item $SrcDir2 -Recurse -Force }
    New-Item -ItemType Directory -Path $SrcDir2 | Out-Null
    Copy-Item $fileB.FullName (Join-Path $SrcDir2 $fileB.Name)
    $srcListing = @(Get-ChildItem $SrcDir -File | ForEach-Object { "$($_.Name)($($_.Length))" })
    $note += "tempSrc=$SrcDir files=$($srcListing -join '|') tempSrc2=$SrcDir2 files=$(@(Get-ChildItem $SrcDir2 -File | ForEach-Object { "$($_.Name)($($_.Length))" }) -join '|')"
    if (@(Get-ChildItem $SrcDir -File).Count -ne 2) { throw "temp source does not hold exactly 2 mp4 copies" }
    if (-not (Assert-SpikeShas 'after-copy' $spikeShaBefore)) { throw "spike mp4 SHA changed during temp copy (forbidden)" }
    Log-Step 'spike-layout' 'PASS' "temp source layout flat (both mp4 COPIES); spike originals untouched (listing 2 mp4s, SHAs unchanged)"

    # Fresh portable settings COPY (the app never touches the real one).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash) darkMode0=$(Get-SettingToggle $TestSettings 'darkMode')"
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    if (Test-Path $HubOut2) { Remove-Item $HubOut2 -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut2 | Out-Null
    $note += "hubOutFresh=$HubOut hubPath=$HubPath hubOut2Fresh=$HubOut2 hubPath2=$HubPath2 portable=$Portable"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch + wizard import (task17 pattern) =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task23-00-launch.png')

    $wiz1 = New-HubViaWizard $HubName $SrcDir $HubOut $NeedleGridHub1 2
    $note += "wizard1: $wiz1"
    Save-FullScreenshot (Shot 'task23-02-grid2-after-wizard.png')
    $hubNow = (Read-JsonRetry $HubPath 20).Json
    if ($null -eq $hubNow) { throw "copy hub .vha2 not readable after wizard import" }
    $imgs = @($hubNow.images)
    $note += "diskImages=[$(@($imgs | ForEach-Object { "file=$($_.fileName) hash=$($_.hash)" }) -join '; ')]"
    $imgA = @($imgs | Where-Object { "$($_.fileName)" -like 'Jeremy Zucker*' })[0]
    $imgB = @($imgs | Where-Object { "$($_.fileName)" -notlike 'Jeremy Zucker*' })[0]
    if ($null -eq $imgA -or $null -eq $imgB) { throw "disk hub does not carry both expected images" }
    $script:HashA = "$($imgA.hash)"
    $script:HashB = "$($imgB.hash)"
    $script:TitleA = Get-HubTitle $imgA
    $script:TitleB = Get-HubTitle $imgB
    $note += "hashA=$script:HashA titleA=[$script:TitleA] hashB=$script:HashB titleB=[$script:TitleB]"
    Log-Step 'wizard-import' 'PASS' "hub 1: 2 videos imported from flat temp source layout; hub on disk has 2 images"

    $tileReady = Poll-FileCond 30 { $null -ne (Get-TileButtonByTitle $script:TitleA) -and $null -ne (Get-TileButtonByTitle $script:TitleB) }
    $note += "tileButtonsReady=$tileReady"
    if (-not $tileReady) { $null = Dump-UIA 'tiles-not-ready'; throw "tile buttons (aria-label titles) not found in grid" }

    # ================= (1) Right-click A -> playlist section =================
    $tileA = Get-TileButtonByTitle $script:TitleA
    $open1 = Open-MenuOnTile $tileA
    $menuOpen = Menu-IsOpen
    $hdr1 = if ($menuOpen) { Test-TextPresent (Get-Root) $MenuAddHeader } else { $null }
    $newBtnSeen = @(Find-ButtonsInMenu $MenuNew).Count
    try { Save-FullScreenshot (Shot 'task23-03-menu-playlist-section.png') } catch {}
    $gateMenuSection = if ($menuOpen -and ($null -ne $hdr1) -and ($newBtnSeen -ge 1)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'menu-playlist-section' $gateMenuSection "right-click tile A ($open1); menu open=$menuOpen header=[$hdr1]; ＋新規作成 buttons=$newBtnSeen (screenshot task23-03-menu-playlist-section.png)"
    if (-not $menuOpen) { $null = Dump-UIA 'menu-not-open'; throw "context menu did not open after right-click" }

    # ================= (2) ＋ 新規作成 -> one playlist with A =================
    $newClick = Click-MenuItemInMenu $MenuNew
    $created = Poll-FileCond 20 { $pl = Get-FirstPlaylist; return ($null -ne $pl -and @($pl.items).Count -eq 1) }
    $plNow = Get-FirstPlaylist
    $plName = if ($plNow) { "$($plNow.name)" } else { '' }
    $it0 = if ($plNow) { @($plNow.items)[0] } else { $null }
    $it0Hash = if ($it0) { "$($it0.hash)" } else { '' }
    $it0Path = if ($it0) { "$($it0.path)" } else { '' }
    $it0Kind = if ($it0) { "$($it0.kind)" } else { '' }
    $it0Hub  = if ($it0) { "$($it0.hubPath)" } else { '' }
    $expPathA = Join-Path $SrcDir "$($imgA.fileName)"
    $pathAOk = ($it0Path -eq $expPathA) -or ((Test-Path $it0Path) -and ((Split-Path $it0Path -Leaf) -eq "$($imgA.fileName)"))
    $gateCreateAdd = if ($created -and $it0Hash -eq $script:HashA -and $it0Kind -eq 'video' -and $it0Hub -eq $HubPath -and $pathAOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'create-add' $gateCreateAdd "menu ＋新規作成 ($newClick); disk: playlist=[$plName] items=$(@($plNow.items).Count) hash=$it0Hash kind=$it0Kind hub=[$it0Hub] path=[$it0Path] expectedPathA=[$expPathA] pathOk=$pathAOk"
    $close1 = Close-Menu
    $note += "menuClosedAfterCreate=$close1"

    # ================= (3) Panel row shows 1本 =================
    $openPanel = Open-Panel
    $countText = Test-TextPresent (Get-Root) $OneItemCount
    $diskItems1 = @(Get-PlaylistItemPaths).Count
    try { Save-FullScreenshot (Shot 'task23-04-panel-one-item.png') } catch {}
    $gatePanelCount = if ($openPanel.Ok -and ($null -ne $countText) -and ($diskItems1 -eq 1)) { 'PASS' } else { 'FAIL' }
    Log-Gate 'panel-row-count' $gatePanelCount "top-bar プレイリスト ($($openPanel.Detail)); row count text=[$countText] expected [$OneItemCount]; disk items=$diskItems1 (screenshot task23-04-panel-one-item.png)"
    if ($null -eq (Get-PanelPinButton)) { $null = Dump-UIA 'panel-no-pin'; throw "playlist row (pin button) not found in panel" }

    # ================= (4) Pin =================
    $pinRetry = Retry-Leg 4 {
        $pl = Get-FirstPlaylist
        if ($null -ne $pl -and $pl.pinned -eq $true) { return 'already-pinned' }
        $pinBtn = Get-PanelPinButton
        if ($null -eq $pinBtn) { return 'no-pin-button' }
        return (Invoke-Or-Click $pinBtn)
    } {
        $pl = Get-FirstPlaylist
        return ($null -ne $pl -and $pl.pinned -eq $true)
    }
    $pinned = $pinRetry.Ok
    $unpinShown = Poll-FileCond 10 { @(Find-ButtonsByNameExact (Get-Root) $LblUnpin).Count -ge 1 }
    $gatePin = if ($pinned -and $unpinShown) { 'PASS' } else { 'FAIL' }
    Log-Gate 'pin' $gatePin "clicked ピン留め retry=$($pinRetry.Detail); disk pinned=$pinned; button now ピン留めを解除=$unpinShown"
    $closePanel1 = Close-Panel
    $note += "panelClosedAfterPin=$closePanel1"

    # ================= (5) Light screenshot of the panel detail =================
    $openPanel2 = Open-Panel
    $detail1 = Open-PlaylistDetail
    Start-Sleep -Milliseconds 1200
    Ensure-Foreground
    Save-FullScreenshot $LightPng
    $lightLuma = Get-ImageMeanLuma $LightPng
    $lightOk = $openPanel2.Ok -and $detail1.Ok -and (Test-Path $LightPng) -and ($lightLuma -gt 150)
    $gateLightShot = if ($lightOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'light-shot' $gateLightShot "panel opened=$($openPanel2.Ok) ($($openPanel2.Detail)); detail opened=$($detail1.Ok) ($($detail1.Detail)); saved $LightPng luma=$lightLuma (light>150 required)"
    $closePanel2 = Close-Panel
    $note += "panelClosedBeforeSecondHub=$closePanel2"

    # ================= Second hub copy (cross-hub leg setup) =================
    # Hub 2 is imported from a ONE-video copy (the other spike mp4) into a
    # second output dir: a real second hub with its own hubPath, asset
    # folder and thumbnail store, opened again by argv after the relaunch.
    $wiz2 = New-HubViaWizard $HubName2 $SrcDir2 $HubOut2 $NeedleGridHub2 1
    $note += "wizard2: $wiz2"
    $hub2Now = (Read-JsonRetry $HubPath2 20).Json
    if ($null -eq $hub2Now) { throw "second hub .vha2 not readable after wizard import" }
    $imgC = @($hub2Now.images)[0]
    if ($null -eq $imgC) { throw "second hub on disk carries no image" }
    $script:HashC = "$($imgC.hash)"
    $script:TitleC = Get-HubTitle $imgC
    $note += "hashC=$script:HashC titleC=[$script:TitleC] hub2=$HubPath2"
    Log-Step 'wizard-import-2' 'PASS' "hub 2: 1 video imported; second hub on disk at $HubPath2"
    [void](Clean-Close 'launch1')
    $proc = $null
    Start-Sleep -Milliseconds 1500

    # ================= Dark relaunch against HUB 2 =================
    $themeHow = Set-DarkModeOnDisk $true
    $playerHow = Set-PreferredPlayerOnDisk
    $note += "launch2 settings: $themeHow $playerHow"
    $l2 = Launch-App $HubPath2; $proc = $l2.Proc; $script:CurProc = $proc
    $note += "launch2 hwnd=$($script:Hwnd) pid=$($proc.Id) hub=$HubPath2"
    $tileReady2 = Poll-FileCond 60 { $null -ne (Get-TileButtonByTitle $script:TitleC) }
    $note += "launch2TilesReady=$tileReady2 gridTotal=$(Get-GridTotalNow)"
    if (-not $tileReady2) { throw "tiles not back after dark relaunch (argv second hub open)" }

    # ================= (6) Add hub 2's video to the same playlist =================
    $expPathC = Join-Path $SrcDir2 "$($imgC.fileName)"
    $open2 = Open-MenuOnTile (Get-TileButtonByTitle $script:TitleC)
    $addCRetry = Retry-Leg 4 {
        if (@(Get-PlaylistItemPaths).Count -ge 2) { return 'already-2' }
        if (-not (Menu-IsOpen)) { $null = Open-MenuOnTile (Get-TileButtonByTitle $script:TitleC) }
        return (Click-MenuItemInMenu $PlaylistName)
    } {
        return (@(Get-PlaylistItemPaths).Count -eq 2)
    }
    $twoAdded = $addCRetry.Ok -and (Wait-PlaylistPaths @($expPathA, $expPathC) 10)
    $pathsNow = @(Get-PlaylistItemPaths)
    $gateSecondAdd = if ($twoAdded) { 'PASS' } else { 'FAIL' }
    Log-Gate 'second-add' $gateSecondAdd "right-click hub-2 tile C ($open2); menu row [$PlaylistName] retry=$($addCRetry.Detail); disk items=$($pathsNow.Count) order=[A=$($pathsNow[0] -eq $expPathA) C=$($pathsNow[1] -eq $expPathC)] twoAdded=$twoAdded"
    $close2 = Close-Menu
    $note += "menuClosedAfterSecondAdd=$close2"

    # ---- (a) per-item hubPath differs: the playlist mixes both hubs ----
    $mixed = Get-FirstPlaylist
    $mixedItems = @($mixed.items)
    $hubPath0 = if ($mixedItems.Count -ge 1) { "$($mixedItems[0].hubPath)" } else { '' }
    $hubPath1 = if ($mixedItems.Count -ge 2) { "$($mixedItems[1].hubPath)" } else { '' }
    $hub0Ok = ($hubPath0 -eq $HubPath)
    $hub1Ok = ($hubPath1 -eq $HubPath2)
    $hubsDiffer = ($hubPath0 -ne $hubPath1) -and $hub0Ok -and $hub1Ok
    $thumbAFile = Join-Path $Portable "playlist-thumbs\$($script:HashA).jpg"
    $thumbCFile = Join-Path $Portable "playlist-thumbs\$($script:HashC).jpg"
    $thumbsOk = (Test-Path $thumbAFile) -and (Test-Path $thumbCFile)
    $gateCrossHub = if ($hubsDiffer -and $thumbsOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'cross-hub' $gateCrossHub "disk item hubPaths=[$hubPath0 | $hubPath1] expected=[$HubPath | $HubPath2] hub1Ok=$hub0Ok hub2Ok=$hub1Ok differ=$hubsDiffer; per-hub thumbnail copies exist=$thumbsOk"

    # ================= (6b) Dark screenshot + panel shows both hubs =================
    $openPanel3 = Open-Panel
    $countText2 = Test-TextPresent (Get-Root) $TwoItemCount
    $detail2 = Open-PlaylistDetail
    $bothShown = Poll-FileCond 10 {
        $removeRows = @(Find-ButtonsByNameExact (Get-Root) $LblRemove).Count
        return ($removeRows -eq 2) -and ($null -ne (Find-TextMatching (Get-Root) $script:TitleA)) -and ($null -ne (Find-TextMatching (Get-Root) $script:TitleC))
    }
    Start-Sleep -Milliseconds 1200
    Ensure-Foreground
    Save-FullScreenshot $DarkPng
    $darkLuma = Get-ImageMeanLuma $DarkPng
    $lumaOk = ($lightLuma -ge 0) -and ($darkLuma -ge 0) -and (($lightLuma - $darkLuma) -gt 60) -and ($darkLuma -lt 120)
    $gateDarkShot = if ($openPanel3.Ok -and $detail2.Ok -and $bothShown -and (Test-Path $DarkPng) -and $lumaOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'dark-shot' $gateDarkShot "panel opened=$($openPanel3.Ok) ($($openPanel3.Detail)); list count 2本=[$countText2]; detail opened=$($detail2.Ok) ($($detail2.Detail)); both hub items shown=$bothShown; saved $DarkPng luma=$darkLuma; light=$lightLuma diff=$([Math]::Round($lightLuma - $darkLuma,1)) ok=$lumaOk (dark<120 and light-dark>60)"

    # ================= (7) Reorder: ↓ on the first row =================
    $before = @(Get-PlaylistItemPaths)
    if ($before.Count -ne 2) { throw "reorder leg needs 2 disk items, has $($before.Count)" }
    $reorderRetry = Retry-Leg 4 {
        $now = @(Get-PlaylistItemPaths)
        if ($now.Count -eq 2 -and $now[0] -eq $before[1] -and $now[1] -eq $before[0]) { return 'already-swapped' }
        $downs = @(Get-PanelButtonsSorted $LblDown)
        if ($downs.Count -lt 1) { return 'no-down-button' }
        return (Invoke-Or-Click $downs[0])
    } {
        $now = @(Get-PlaylistItemPaths)
        return ($now.Count -eq 2 -and $now[0] -eq $before[1] -and $now[1] -eq $before[0])
    }
    $reordered = $reorderRetry.Ok
    $after = @(Get-PlaylistItemPaths)
    $gateReorder = if ($reordered) { 'PASS' } else { 'FAIL' }
    Log-Gate 'reorder' $gateReorder "↓ on first row retry=$($reorderRetry.Detail); disk before=[$($before -join ' | ')] after=[$($after -join ' | ')] swapped=$reordered"

    # ================= (8) ▶ -> playlist-play.pls in disk order =================
    if (Test-Path $PlsPath) { Remove-Item $PlsPath -Force }
    $playRetry = Retry-Leg 4 {
        if (Test-Path $PlsPath) { return 'already-written' }
        $playBtn = @(Find-ButtonsByNameExact (Get-Root) $BtnPlay)
        if ($playBtn.Count -lt 1) { return 'no-play-button' }
        return (Invoke-Or-Click $playBtn[0])
    } { Test-Path $PlsPath }
    $plsWritten = $playRetry.Ok
    $plsLines = Get-PlsLines
    $order = @(Get-PlaylistItemPaths)
    # (b) the .pls must carry both hubs' items: the two disk hubPaths differ
    # and each .pls path belongs to one of them (paths are absolute).
    $mixedAtPlay = @((Get-FirstPlaylist).items | ForEach-Object { "$($_.hubPath)" } | Select-Object -Unique)
    $hubsAtPlayOk = ($mixedAtPlay.Count -eq 2) -and ($mixedAtPlay -contains $HubPath) -and ($mixedAtPlay -contains $HubPath2)
    $plsOk = $false
    $plsDetail = 'pls-missing'
    if ($null -ne $plsLines) {
        $f1 = @($plsLines | Where-Object { $_ -like 'File1=*' })[0]
        $f2 = @($plsLines | Where-Object { $_ -like 'File2=*' })[0]
        $f1v = if ($f1) { $f1.Substring(6) } else { '' }
        $f2v = if ($f2) { $f2.Substring(6) } else { '' }
        $want1 = if ($order.Count -ge 1) { $order[0] } else { '<none>' }
        $want2 = if ($order.Count -ge 2) { $order[1] } else { '<none>' }
        $exact = ($f1v -eq $want1) -and ($f2v -eq $want2)
        $byName = ($f1v.EndsWith((Split-Path $want1 -Leaf))) -and ($f2v.EndsWith((Split-Path $want2 -Leaf)))
        $entries = @($plsLines | Where-Object { $_ -like 'File*=*' }).Count
        $plsOk = ($plsLines[0] -eq '[playlist]') -and $plsLines.Contains('NumberOfEntries=2') -and $entries -eq 2 -and $exact -and $byName -and $plsLines.Contains('Version=2')
        $plsDetail = "lines=$($plsLines -join ' || ') file1=[$f1v] file2=[$f2v] want=[$want1 | $want2] exact=$exact byName=$byName entries=$entries hubsAtPlay=[$($mixedAtPlay -join ' | ')] hubsAtPlayOk=$hubsAtPlayOk"
    }
    $gatePlayPls = if ($plsWritten -and $plsOk -and $hubsAtPlayOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'play-pls' $gatePlayPls "▶ clicked retry=$($playRetry.Detail); pls written=$plsWritten path=$PlsPath; $plsDetail"

    # ================= (9) Remove one item -> files intact =================
    $rmRetry = Retry-Leg 4 {
        if (@(Get-PlaylistItemPaths).Count -eq 1) { return 'already-1' }
        $rmBtns = @(Get-PanelButtonsSorted $LblRemove)
        if ($rmBtns.Count -lt 1) { return 'no-remove-button' }
        return (Invoke-Or-Click $rmBtns[0])
    } {
        return (@(Get-PlaylistItemPaths).Count -eq 1)
    }
    $oneLeft = $rmRetry.Ok
    $pathsLeft = @(Get-PlaylistItemPaths)
    $filesStill = @($expPathA, $expPathC) | ForEach-Object { Test-Path $_ }
    $filesStillOk = -not ($filesStill -contains $false)
    $gateRemoveOne = if ($oneLeft -and $filesStillOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'remove-one' $gateRemoveOne "✕ on first row retry=$($rmRetry.Detail); disk items=1=$oneLeft left=[$($pathsLeft -join ' | ')]; media files still exist=$filesStillOk ($($filesStill -join ','))"

    # ================= (10) Delete the playlist -> files intact =================
    $backBtn = @(Find-ButtonsByName (Get-Root) $BtnBack)
    $backClick = if ($backBtn.Count -ge 1) { Invoke-Or-Click $backBtn[0] } else { 'FAILED no back' }
    $listShown = Poll-FileCond 10 { @(Find-ButtonsByNameExact (Get-Root) $LblDelete).Count -ge 1 }
    $delBtn = @(Find-ButtonsByNameExact (Get-Root) $LblDelete)
    $delClick = if ($delBtn.Count -ge 1) { Invoke-Or-Click $delBtn[0] } else { 'FAILED no 🗑' }
    $cancelEl = $null
    for ($i = 0; $i -lt 30 -and $null -eq $cancelEl; $i++) {
        Start-Sleep -Milliseconds 400
        $cancelEl = @(Find-ButtonsByNameExact (Get-Root) $BtnCancel) | Select-Object -First 1
    }
    $modalText = if ($null -ne $cancelEl) { Test-TextPresent (Get-Root) $ConfirmKeep } else { $null }
    # Confirm with retries: one mouse click can be lost to a rerender
    # (observed once: the modal stayed open, disk unchanged). Invoke the
    # nearest 削除 button by pattern, then poll the disk; retry while the
    # modal is still up.
    $confirmClick = 'no-modal'
    $deleted = $false
    if ($null -ne $cancelEl) {
        for ($attempt = 1; $attempt -le 4 -and -not $deleted; $attempt++) {
            $cancelNow = @(Find-ButtonsByNameExact (Get-Root) $BtnCancel) | Select-Object -First 1
            if ($null -eq $cancelNow) { break }
            $ar = $cancelNow.Current.BoundingRectangle
            $aCy = $ar.Y + $ar.Height / 2
            $best = $null; $bestD = [double]::MaxValue
            foreach ($b in @(Find-ButtonsByNameExact (Get-Root) $LblDelete)) {
                try {
                    $r = $b.Current.BoundingRectangle
                    $d = [Math]::Abs(($r.Y + $r.Height / 2) - $aCy)
                    if ($d -lt $bestD) { $bestD = $d; $best = $b }
                } catch {}
            }
            if ($null -eq $best) { $confirmClick = "FAILED no 削除 near cancel (attempt $attempt)"; break }
            $how = Invoke-Or-Click $best
            $confirmClick = "$how dist=$([Math]::Round($bestD,1)) attempt=$attempt"
            $deleted = Poll-FileCond 8 {
                $file = Read-Playlists
                return ($null -ne $file -and @($file.playlists).Count -eq 0)
            }
        }
    }
    $filesAfterDelete = @($expPathA, $expPathC) | ForEach-Object { Test-Path $_ }
    $filesAfterOk = -not ($filesAfterDelete -contains $false)
    $modalGone = Poll-FileCond 5 { @(Find-ButtonsByNameExact (Get-Root) $BtnCancel).Count -eq 0 }
    $gateDeletePl = if ($listShown -and ($null -ne $cancelEl) -and ($null -ne $modalText) -and $deleted -and $filesAfterOk) { 'PASS' } else { 'FAIL' }
    Log-Gate 'delete-playlist' $gateDeletePl "back to list ($backClick list=$listShown); 🗑 ($delClick); confirmation shown=$($null -ne $cancelEl) keep-videos text=[$modalText]; confirm 削除 ($confirmClick) modalGone=$modalGone; disk playlists=0=$deleted; media files still exist=$filesAfterOk ($($filesAfterDelete -join ','))"

    # ================= Clean close =================
    [void](Clean-Close 'launch2')
    $proc = $null
    Log-Step 'clean-close' 'PASS' "clean X exit after all legs"

    $allGates = @($gateMenuSection,$gateCreateAdd,$gatePanelCount,$gatePin,$gateSecondAdd,$gateCrossHub,$gateLightShot,$gateDarkShot,$gateReorder,$gatePlayPls,$gateRemoveOne,$gateDeletePl)
    $corePass = ($allGates -notcontains 'FAIL') -and ($allGates -notcontains 'FAIL-DEAD')
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task23-99-failure.png') }
    } catch {}
    try { $null = Dump-UIA 'failure' } catch {}
    $note += "EXCEPTION: $_"
    Log-Step 'journey-exception' 'FAIL' "$_"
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
    # ---- real playlists.json: never written by this gate ----
    # The app runs with PORTABLE_EXECUTABLE_DIR set, so it cannot touch the
    # real config path ($realTouched stays false): verify byte-identity
    # instead of writing anything back. The restore/remove branches exist
    # only for a future non-portable variant that sets $realTouched.
    try {
        if (-not $realTouched) {
            $shaNow = if (Test-Path $RealPlaylists) { (Get-FileHash $RealPlaylists -Algorithm SHA256).Hash } else { 'ABSENT' }
            $realRestoreOk = ($shaNow -eq $realPlaylistsShaBefore)
            $note += "realPlaylistsUntouched verified sha=$shaNow expected=$realPlaylistsShaBefore ok=$realRestoreOk"
        } elseif ($realPlaylistsExisted) {
            if (-not $realBackupOk) { throw "real playlists.json existed but no verified backup is available" }
            Copy-Item $RealBackup $RealPlaylists -Force -ErrorAction Stop
            $shaNow = (Get-FileHash $RealPlaylists -Algorithm SHA256).Hash
            $realRestoreOk = ($shaNow -eq $realPlaylistsShaBefore)
            $note += "realPlaylistsRestored sha=$shaNow expected=$realPlaylistsShaBefore ok=$realRestoreOk"
        } else {
            if (Test-Path $RealPlaylists) { Remove-Item $RealPlaylists -Force -ErrorAction Stop }
            $realRestoreOk = -not (Test-Path $RealPlaylists)
            $note += "realPlaylistsCreatedByRunRemoved ok=$realRestoreOk"
        }
    } catch {
        $realRestoreOk = $false
        $note += "realPlaylistsRestoreFailed: $_"
    }
}

# ---------- Originals guard (after; asserted) ----------
$vcHubShaAfter = $null; $vcSettingsShaAfter = $null
$realSettingsShaAfter = 'ABSENT'
try {
    $vcHubShaAfter = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaAfter = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $guardOk = ($vcHubShaAfter -eq $vcHubShaBefore) -and ($vcSettingsShaAfter -eq $vcSettingsShaBefore)
    if (Test-Path $RealSettings) { $realSettingsShaAfter = (Get-FileHash $RealSettings -Algorithm SHA256).Hash }
    $guardOk = $guardOk -and ($realSettingsShaAfter -eq $realSettingsShaBefore)
    $note += "vcHubShaAfter=$vcHubShaAfter unchanged=$($vcHubShaAfter -eq $vcHubShaBefore) vcSettingsShaAfter=$vcSettingsShaAfter unchanged=$($vcSettingsShaAfter -eq $vcSettingsShaBefore) realSettingsShaAfter=$realSettingsShaAfter unchanged=$($realSettingsShaAfter -eq $realSettingsShaBefore)"
    $finalSpike = Assert-SpikeListing 'final'
    $spikeFinalOk = ($finalSpike.Count -eq 2) -and (Assert-SpikeShas 'final' $spikeShaBefore)
    $note += "spikeFinalOk=$spikeFinalOk"
} catch {
    $note += "guardAfterCheckFailed: $_"
}
$gateConfigGuard = if ($realRestoreOk -and $guardOk) { 'PASS' } else { 'FAIL' }
Log-Gate 'config-guard' $gateConfigGuard "real playlists.json restore ok=$realRestoreOk (existedBefore=$realPlaylistsExisted shaBefore=$realPlaylistsShaBefore); fixture hub/settings SHAs unchanged=$guardOk; real settings.json unchanged=$($realSettingsShaAfter -eq $realSettingsShaBefore)"
$pass = $corePass -and $realRestoreOk -and $guardOk -and $spikeFinalOk

$entry = [ordered]@{
    journey = 'task23-playlists'
    pass = $pass
    corePass = $corePass
    gates = ($gateResults -join '; ')
    realRestoreOk = $realRestoreOk
    guardOk = $guardOk
    spikeFinalOk = $spikeFinalOk
    realPlaylistsShaBefore = $realPlaylistsShaBefore
    vcHubShaBefore = $vcHubShaBefore
    vcHubShaAfter = $vcHubShaAfter
    vcSettingsShaBefore = $vcSettingsShaBefore
    vcSettingsShaAfter = $vcSettingsShaAfter
    notes = ($note -join '; ')
}
$line = $entry | ConvertTo-Json -Compress
Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
Write-Output $line
Write-Output "SUMMARY pass=$pass corePass=$corePass realRestoreOk=$realRestoreOk guardOk=$guardOk spikeFinalOk=$spikeFinalOk"
Write-Output "GATES:"
foreach ($g in $gateResults) { Write-Output "  $g" }
if ($pass) { exit 0 } else { exit 1 }
