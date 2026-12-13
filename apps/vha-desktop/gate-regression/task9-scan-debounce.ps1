# Task 9 (Phase 3 slice 1): GUI verification of the debounced scan save.
# Journey:
#   Launch 1: wizard-create a NEW hub from the 2 approved spike-video
#     copies ONLY (dioxus-spike-videos; never Downloads\aniota) into a
#     fresh temp output dir -> import completes, grid shows 2 items
#     with 2 thumbnails -> CORE ASSERTION: WITHOUT closing the app and
#     WITHOUT invoking any further mutation (no Play, no settings
#     toggle), wait 5s (beyond the app's 2s SCAN_SAVE_DEBOUNCE after
#     the last accumulation, which precedes grid completion) -> while
#     the process is STILL ALIVE and the window still visible, read
#     the on-disk .vha2 and assert images count == 2 -> clean X close
#     (flushes hub) -> verify on-disk .vha2 still has 2 images.
#   Launch 2: reopen the NEW hub from disk -> grid still 2 items ->
#     clean X close.
# Originals guarded: visual-check2 hub SHA-256 must stay
# 2BBF4BD6...04B before and after; visual-check2 portable/settings.json
# untouched (app runs against a fresh temp settings COPY via
# PORTABLE_EXECUTABLE_DIR). The guarded hub path prefers
# C:\Users\match\Downloads\visual-check2\gerrardon.vha2 when it exists
# and otherwise falls back to the %TEMP%\opencode\visual-check2 copy
# used by task8; the path actually used is recorded in the JSONL.
# Evidence (JSONL + screenshots) goes to task9-out/ next to this script.
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$NeedleGrid2 = 'rendering 0..2 of 2'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$HubName     = 'dioxus task9 hub'
$DebounceWaitSec = 5

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task9-out'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-spike-videos'
$HubOut   = Join-Path $env:TEMP 'opencode\dioxus-task9-hub-out'
$NewHub   = Join-Path $HubOut "$HubName.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcSettings     = Join-Path (Split-Path $VcHub -Parent) 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable = Join-Path $env:TEMP 'opencode\dioxus-task9-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task9-scan-debounce-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "source dir must never be aniota: $SrcDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT9 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T9 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT9 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@

function Shot([string]$name) { return (Join-Path $OutDir $name) }
function Save-FullScreenshot([string]$path) {
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $vs.Width, $vs.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($vs.X, $vs.Y, 0, 0, $bmp.Size)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
function Get-Buttons($root) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
    return $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
}
function Find-ButtonsByName($root, [string]$name) {
    $out = @()
    foreach ($b in (Get-Buttons $root)) {
        if ($b.Current.Name -eq $name -or $b.Current.Name.Contains($name)) { $out += $b }
    }
    return $out
}
function Invoke-ButtonByName($root, [string]$name, [int]$index = 0) {
    $matches = @(Find-ButtonsByName $root $name)
    if ($index -ge $matches.Count) { return $false }
    $matches[$index].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    return $true
}
function Test-ButtonEnabled($root, [string]$name) {
    $matches = @(Find-ButtonsByName $root $name)
    if ($matches.Count -eq 0) { return $false }
    return $matches[0].Current.IsEnabled
}
function Test-TextPresent($root, [string]$needle) {
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) {
        try { $n = $el.Current.Name; if ($n -and $n.Contains($needle)) { return $n } } catch {}
    }
    return $null
}
function Wait-Text($root, [string]$needle, [int]$seconds) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { $t = Test-TextPresent $root $needle; if ($t) { return $t } } catch {}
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
    # Wait for the native dialog to actually appear before typing, and
    # bring it to the foreground (task8 flow typed after a fixed sleep;
    # a slow dialog open loses the keys to the wizard behind it).
    for ($i = 0; $i -lt 40 -and -not (Test-FolderDialogOpen); $i++) {
        Start-Sleep -Milliseconds 250
    }
    try {
        $dlgTitle2 = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x30FC,0x306E,0x9078,0x629E)
        $rootEl2 = [System.Windows.Automation.AutomationElement]::RootElement
        $cond2 = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $dlgTitle2)
        $dlg2 = $rootEl2.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond2)
        if ($null -ne $dlg2) { [void][Win32T9]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
function Get-DialogWindows([int]$pid_) {
    $out = @()
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $children = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $children) {
        try { if ($el.Current.ProcessId -eq $pid_ -and $el.Current.ClassName -eq '#32770') { $out += $el } } catch {}
    }
    return $out
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T9]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32T9]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T9]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT9
    [void][Win32T9]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T9]::SetForegroundWindow($h)
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($h)
    $ready = $false
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            $root = [System.Windows.Automation.AutomationElement]::FromHandle($h)
            $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
            $ready = ($names -contains $BtnHome) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings)
        } catch {}
    }
    if (-not $ready) { throw "header buttons not ready" }
    return @{ Proc = $p; Hwnd = $h; Root = $root }
}
function Open-HubViaDialog($launch, [string]$path) {
    $proc = $launch.Proc; $hwnd = $launch.Hwnd; $root = $launch.Root
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub button not invoked" }
    Start-Sleep -Milliseconds 1800
    $dlgs = @(Get-DialogWindows $proc.Id)
    if ($dlgs.Count -ge 1) {
        try { [void][Win32T9]::SetForegroundWindow([IntPtr]$dlgs[0].Current.NativeWindowHandle) } catch {}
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
# Read the on-disk hub JSON, retrying only on parse/read errors (an
# atomic replace in flight); a successfully parsed count is returned
# as-is so a wrong count is a real assertion failure, not masked.
function Read-DiskHub([string]$hubFile, [int]$retrySec = 10) {
    $deadline = (Get-Date).AddSeconds($retrySec)
    $lastErr = $null
    while ($true) {
        try {
            $json = Get-Content $hubFile -Raw | ConvertFrom-Json
            return @{ Json = $json; Count = @($json.images).Count; Err = $null }
        } catch {
            $lastErr = "$_"
            if ((Get-Date) -ge $deadline) { return @{ Json = $null; Count = -1; Err = $lastErr } }
            Start-Sleep -Milliseconds 500
        }
    }
}

$note = @()
$pass = $false
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }
    foreach ($f in @($VcHub, $VcSettings, $SrcDir)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }
    $note += "vcHubPathUsed=$VcHub downloadsHubExists=$(Test-Path $DownloadsVcHub)"
    $srcFiles = @(Get-ChildItem $SrcDir -File)
    $mp4s = @($srcFiles | Where-Object { $_.Extension -eq '.mp4' })
    $note += "srcDir=$SrcDir srcFiles=$($srcFiles.Count) mp4s=$($mp4s.Count) names=$(($mp4s | ForEach-Object { $_.Name }) -join '|')"
    if ($srcFiles.Count -ne 2 -or $mp4s.Count -ne 2) { throw "source folder does not hold exactly 2 mp4s" }

    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "visual-check2 hub SHA differs from known 2BBF... value BEFORE journey" }

    # Fresh portable settings COPY + fresh wizard output dir.
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash)"
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutCleaned=$HubOut"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ---------- Launch 1: wizard-create NEW hub ----------
    $l1 = Launch-App; $proc = $l1.Proc; $hwnd = $l1.Hwnd; $root = $l1.Root
    $note += "launch1 hwnd=$hwnd pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task9-01-launch1-start.png')

    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked" }
    Start-Sleep -Milliseconds 1200
    $setHow = Set-EditValue $root $AriaHubName $HubName
    $note += "hubNameSet=$setHow value=$HubName"
    Start-Sleep -Milliseconds 600
    $selectButtons = @(Find-ButtonsByName $root $BtnSelect)
    if ($selectButtons.Count -lt 1) { throw "source folder button not found" }
    $sorted = @($selectButtons | Sort-Object { $_.Current.BoundingRectangle.Y })
    $sorted[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1800
    $pick1 = Pick-FolderViaDialog $SrcDir
    $note += "sourcePick=$pick1"
    Start-Sleep -Milliseconds 1500
    $srcText = Wait-Text $root $SrcDir 10
    $note += "sourcePathShown=[$srcText]"
    if ($null -eq $srcText) { throw "source path not shown after folder pick" }
    $changeButtons = @(Find-ButtonsByName $root $BtnChange)
    $note += "changeButtonsFound=$($changeButtons.Count)"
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
    $outText = Test-TextPresent $root $HubOut
    $note += "outputPathShown=[$outText]"
    if ($null -eq $outText) { throw "output path not shown after folder pick" }
    $createEnabled = Test-ButtonEnabled $root $BtnCreate
    $note += "createEnabledAfterFill=$createEnabled"
    if (-not $createEnabled) { throw "Create button not enabled after fill" }
    [void][Win32T9]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 400
    Save-FullScreenshot (Shot 'task9-02-wizard-filled.png')

    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $note += "createInvoked=1"
    $grid2 = $null; $progressShot = $false
    for ($i = 0; $i -lt 300 -and $null -eq $grid2; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd) } catch {}
        try { $grid2 = Test-TextPresent $root $NeedleGrid2 } catch {}
        if (-not $progressShot -and $i -ge 3) {
            try { Save-FullScreenshot (Shot 'task9-03-import-progress.png') } catch {}
            $progressShot = $true
        }
    }
    $note += "importGrid=[$grid2]"
    if ($null -eq $grid2) { throw "grid with 2 items never appeared after import" }
    $thumbDir = Join-Path $HubOut "vha-$HubName\thumbnails"
    $thumbs = @()
    for ($i = 0; $i -lt 60; $i++) {
        $thumbs = @()
        if (Test-Path $thumbDir) { $thumbs = @(Get-ChildItem $thumbDir -Filter *.jpg) }
        if ($thumbs.Count -ge 2) { break }
        Start-Sleep -Milliseconds 1000
    }
    $note += "thumbsAfterImport=$($thumbs.Count) thumbDir=$thumbDir"
    if ($thumbs.Count -ne 2) { throw "expected 2 thumbnails after import, found $($thumbs.Count)" }
    [void][Win32T9]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 1500
    Save-FullScreenshot (Shot 'task9-04-import-grid2.png')

    # ---------- CORE: debounce wait WITHOUT closing, disk read while alive ----------
    # No close click, no Play, no settings change from here until the
    # on-disk count has been read. The last scan accumulation precedes
    # grid completion, so a 5s quiet wait here exceeds the app's 2s
    # SCAN_SAVE_DEBOUNCE (requirement: wait beyond 2s, at least 3s).
    $proc.Refresh()
    $aliveBeforeWait = -not $proc.HasExited
    $visibleBeforeWait = [Win32T9]::IsWindowVisible($hwnd)
    $note += "coreAliveBeforeWait=$aliveBeforeWait visibleBeforeWait=$visibleBeforeWait waitSec=$DebounceWaitSec"
    if (-not ($aliveBeforeWait -and $visibleBeforeWait)) { throw "app not alive/visible before debounce wait" }
    $waitStart = Get-Date
    Start-Sleep -Seconds $DebounceWaitSec
    $waitElapsed = ((Get-Date) - $waitStart).TotalSeconds
    $proc.Refresh()
    $aliveAfterWait = -not $proc.HasExited
    $visibleAfterWait = [Win32T9]::IsWindowVisible($hwnd)
    $note += "coreAliveAfterWait=$aliveAfterWait visibleAfterWait=$visibleAfterWait waitElapsedSec=$([Math]::Round($waitElapsed,2)) closeClicked=false"
    if (-not ($aliveAfterWait -and $visibleAfterWait)) { throw "app did not stay alive/visible through debounce wait" }
    if ($waitElapsed -lt 3) { throw "debounce wait shorter than 3s (elapsed=$waitElapsed)" }
    if (-not (Test-Path $NewHub)) { throw "created .vha2 not found on disk while app alive: $NewHub" }
    $diskRead = Read-DiskHub $NewHub 10
    $proc.Refresh()
    $aliveDuringDiskRead = -not $proc.HasExited
    $visibleDuringDiskRead = [Win32T9]::IsWindowVisible($hwnd)
    $inputPaths = @()
    if ($null -ne $diskRead.Json) {
        try {
            $diskRead.Json.inputDirs.PSObject.Properties | ForEach-Object { $inputPaths += "$($_.Value.path)" }
        } catch {}
    }
    $note += "coreDiskReadWhileAlive alive=$aliveDuringDiskRead visible=$visibleDuringDiskRead diskImages=$($diskRead.Count) hubName=$($diskRead.Json.hubName) inputDirs=$(($inputPaths) -join '|') readErr=$($diskRead.Err)"
    Save-FullScreenshot (Shot 'task9-05-debounce-disk2-while-alive.png')
    if (-not ($aliveDuringDiskRead -and $visibleDuringDiskRead)) { throw "app not alive/visible during on-disk read" }
    if ($diskRead.Count -ne 2) { throw "CORE ASSERTION FAILED: on-disk .vha2 images=$($diskRead.Count) (expected 2) while app still running after ${DebounceWaitSec}s wait" }
    if (($inputPaths -join '|') -match 'aniota') { throw "on-disk inputDirs reference aniota (forbidden scan source)" }
    if (($inputPaths -contains $SrcDir) -eq $false) { $note += "WARN inputDirs does not literally contain SrcDir (check paths above)" }

    # ---------- Launch 1: clean close (flushes) ----------
    $clickInfo = Click-CloseX $hwnd
    $note += "close1: $clickInfo"
    $exited1 = Wait-Exited $proc 15
    $note += "exitedAfterCleanClose=$exited1 exitCode1=$(try{$proc.ExitCode}catch{'+'})"
    if (-not $exited1) { throw "process did not exit after clean close" }
    $proc = $null

    $afterCloseRead = Read-DiskHub $NewHub 10
    $note += "diskImagesAfterClose1=$($afterCloseRead.Count)"
    if ($afterCloseRead.Count -ne 2) { throw "on-disk hub does not hold 2 images after clean close" }

    # ---------- Launch 2: reopen NEW hub from disk ----------
    $l2 = Launch-App; $proc = $l2.Proc; $hwnd = $l2.Hwnd; $root = $l2.Root
    $note += "launch2 hwnd=$hwnd pid=$($proc.Id)"
    $dlgCount2 = Open-HubViaDialog $l2 $NewHub
    $note += "reopenDialogs=$dlgCount2"
    $grid2b = Wait-Text $root $NeedleGrid2 15
    $note += "reopenGrid=[$grid2b]"
    if ($null -eq $grid2b) { throw "reopened hub grid still-2 not found" }
    Save-FullScreenshot (Shot 'task9-06-reopen-grid2.png')

    $clickInfo2 = Click-CloseX $hwnd
    $note += "close2: $clickInfo2"
    $exited2 = Wait-Exited $proc 15
    $note += "exitedAfterReopenClose=$exited2"
    if (-not $exited2) { throw "process did not exit after reopen close" }
    $proc = $null

    $finalRead = Read-DiskHub $NewHub 10
    $note += "finalDiskImages=$($finalRead.Count)"
    if ($finalRead.Count -ne 2) { throw "final on-disk hub does not hold 2 images" }

    # ---------- Originals guard (after) ----------
    $vcHubShaAfter = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaAfter = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaAfter=$vcHubShaAfter unchanged=$($vcHubShaAfter -eq $vcHubShaBefore) vcSettingsShaAfter=$vcSettingsShaAfter unchanged=$($vcSettingsShaAfter -eq $vcSettingsShaBefore)"
    if ($vcHubShaAfter -ne $KnownHubSha) { throw "ORIGINAL visual-check2 hub SHA changed!" }
    if ($vcSettingsShaAfter -ne $vcSettingsShaBefore) { throw "ORIGINAL visual-check2 settings.json SHA changed!" }

    $pass = $true
} catch {
    try { Save-FullScreenshot (Shot 'task9-99-failure.png') } catch {}
    $note += "EXCEPTION: $_"
    $pass = $false
} finally {
    $env:PORTABLE_EXECUTABLE_DIR = $prevPortable
    if ($proc) {
        try {
            $proc.Refresh()
            if (-not $proc.HasExited) {
                $note += "cleanup: killing pid $($proc.Id)"
                Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
    try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
}

$entry = [ordered]@{ journey = 'task9-scan-debounce'; pass = $pass; debounceWaitSec = $DebounceWaitSec; notes = ($note -join '; ') }
$line = $entry | ConvertTo-Json -Compress
Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
Write-Output $line
Write-Output "SUMMARY pass=$pass"
if ($pass) { exit 0 } else { exit 1 }
