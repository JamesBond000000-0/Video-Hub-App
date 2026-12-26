# Task 8 (Phase 2 final verification): single fresh end-to-end journey.
# Launch 1: open spike hub COPY (dioxus-spike-hub, read-only: grid +
#   details, no Play) -> wizard-create a NEW hub from the 2 approved
#   spike videos into a fresh temp output dir -> import completes,
#   grid shows 2 items with thumbnails -> change a setting (dark mode
#   toggle, save-on-change persisted to the temp settings copy) ->
#   clean X close (flushes hub) -> verify on-disk .vha2 has 2 images.
# Launch 2: reopen the NEW hub from disk -> grid still 2 items ->
#   forced save failure once (hub file replaced by same-name dir,
#   Task 7 injection; inputDirs rewritten to a nonexistent folder
#   first so Play's launch fails harmlessly) -> Play makes it dirty
#   -> X -> stays open 3s idle with error dialog -> fix destination
#   -> X -> exits, timesPlayed persisted.
# Originals guarded: spike hub + visual-check2 hub SHA-256 must stay
# 2BBF4BD6...04B; visual-check2 portable/settings.json untouched
# (app runs against a temp copy via PORTABLE_EXECUTABLE_DIR).
# This single forced-failure close is labeled as such; it is NOT a
# re-run of the Task 1/Task 7 20-trial gate procedures.
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPlay     = JP @(0x518D,0x751F)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$DlgSaveFail = JP @(0x30A8,0x30E9,0x30FC) # error dialog heading (current UI; verified in task7 trials 2026-12-26)
$NeedleSpikeGrid = 'rendering 0..1 of 1'
$NeedleGrid2     = 'rendering 0..2 of 2'
$NeedleRes       = '1920' + [char]0xD7 + '1080'
$NeedleCloseErr  = 'Changes could not be saved'
$NeedleUnsaved   = 'visible but unsaved'
$KnownHubSha     = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$HubName         = 'dioxus task8 hub'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task8-out'
$SpikeHub = Join-Path $env:TEMP 'opencode\dioxus-spike-hub\gerrardon.vha2'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-spike-videos'
$HubOut   = Join-Path $env:TEMP 'opencode\dioxus-task8-hub-out'
$NewHub   = Join-Path $HubOut "$HubName.vha2"
$Stash    = "$NewHub.stash"
$VcDir    = Join-Path $env:TEMP 'opencode\visual-check2'
$VcHub    = Join-Path $VcDir 'gerrardon.vha2'
$VcSettings = Join-Path $VcDir 'portable\settings.json'
$Portable = Join-Path $env:TEMP 'opencode\dioxus-task8-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$NonexistentInput = Join-Path $env:TEMP 'opencode\task8-nonexistent-input'
$WindowTitle = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task8-e2e-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if (Test-Path $NonexistentInput) { Remove-Item $NonexistentInput -Recurse -Force }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT8 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T8 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT8 rect);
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
    [void][Win32T8]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32T8]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T8]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT8
    [void][Win32T8]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24; $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}
function Find-TileRect($root) {
    # Poll: tile elements appear only after thumbnail load and their UIA
    # type/size vary with grid rendering. Accept the largest
    # clickable-looking element below the "rendering ..." text.
    for ($attempt = 0; $attempt -lt 40; $attempt++) {
        $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $gridTop = 0
        foreach ($el in $all) {
            try {
                if ($el.Current.Name -match '^rendering') { $gridTop = $el.Current.BoundingRectangle.Bottom; break }
            } catch {}
        }
        $best = $null; $bestArea = 0
        foreach ($el in $all) {
            try {
                if ($el.Current.ControlType.ProgrammaticName -match 'Image|Button|Group') {
                    $r = $el.Current.BoundingRectangle
                    if ($r.Width -gt 80 -and $r.Height -gt 40 -and $r.Top -ge ($gridTop - 5)) {
                        $area = $r.Width * $r.Height
                        if ($area -gt $bestArea) { $bestArea = $area; $best = $r }
                    }
                }
            } catch {}
        }
        if ($best) { return $best }
        Start-Sleep -Milliseconds 500
    }
    return $null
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
    [void][Win32T8]::SetForegroundWindow($h)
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
        try { [void][Win32T8]::SetForegroundWindow([IntPtr]$dlgs[0].Current.NativeWindowHandle) } catch {}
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
function Break-Hub([string]$hubFile) {
    Move-Item $hubFile $Stash -Force
    New-Item -ItemType Directory -Path $hubFile | Out-Null
}
function Fix-Hub([string]$hubFile) {
    if (Test-Path $hubFile) { Remove-Item $hubFile -Recurse -Force }
    Move-Item $Stash $hubFile -Force
}

$note = @()
$pass = $false
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }
    foreach ($f in @($SpikeHub, $VcHub, $VcSettings)) {
        if (-not (Test-Path $f)) { throw "guard file missing: $f" }
    }
    $srcFiles = @(Get-ChildItem $SrcDir -File)
    $mp4s = @($srcFiles | Where-Object { $_.Extension -eq '.mp4' })
    $note += "srcFiles=$($srcFiles.Count) mp4s=$($mp4s.Count)"
    if ($srcFiles.Count -ne 2 -or $mp4s.Count -ne 2) { throw "source folder does not hold exactly 2 mp4s" }

    $spikeShaBefore = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "spikeShaBefore=$spikeShaBefore vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore"
    if ($spikeShaBefore -ne $KnownHubSha) { throw "spike hub SHA differs from known 2BBF... value BEFORE journey" }
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "visual-check2 hub SHA differs from known 2BBF... value BEFORE journey" }

    # Fresh portable settings COPY + fresh wizard output dir + fresh input rewrite target.
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $darkBefore = (Get-Content $TestSettings -Raw | ConvertFrom-Json).buttonSettings.darkMode.toggled
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash) darkBefore=$darkBefore"
    if (Test-Path $HubOut) { Remove-Item $HubOut -Recurse -Force }
    New-Item -ItemType Directory -Path $HubOut | Out-Null
    $note += "hubOutCleaned=$HubOut"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ---------- Launch 1: spike hub (read-only) ----------
    $l1 = Launch-App; $proc = $l1.Proc; $hwnd = $l1.Hwnd; $root = $l1.Root
    $note += "launch1 hwnd=$hwnd pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task8-01-launch1-start.png')

    $dlgCount = Open-HubViaDialog $l1 $SpikeHub
    $note += "spikeOpenDialogs=$dlgCount"
    $grid1 = Wait-Text $root $NeedleSpikeGrid 15
    $note += "spikeGrid=[$grid1]"
    if ($null -eq $grid1) { throw "spike hub grid not found" }
    Save-FullScreenshot (Shot 'task8-02-spike-grid.png')
    $tile = Find-TileRect $root
    if ($null -eq $tile) { throw "spike grid tile not found" }
    Mouse-Click ([int]($tile.X + $tile.Width / 2)) ([int]($tile.Y + $tile.Height / 2))
    Start-Sleep -Milliseconds 900
    $resText = Test-TextPresent $root $NeedleRes
    $note += "spikeDetailsRes=[$resText]"
    if ($null -eq $resText) { throw "spike hub details resolution not shown" }
    Save-FullScreenshot (Shot 'task8-03-spike-details.png')

    # ---------- Launch 1: wizard-create NEW hub ----------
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
    [void][Win32T8]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 400
    Save-FullScreenshot (Shot 'task8-04-wizard-filled.png')

    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $note += "createInvoked=1"
    $grid2 = $null; $progressShot = $false
    for ($i = 0; $i -lt 300 -and $null -eq $grid2; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd) } catch {}
        try { $grid2 = Test-TextPresent $root $NeedleGrid2 } catch {}
        if (-not $progressShot -and $i -ge 3) {
            try { Save-FullScreenshot (Shot 'task8-05-import-progress.png') } catch {}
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
    [void][Win32T8]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 1500
    Save-FullScreenshot (Shot 'task8-06-import-grid2.png')

    # ---------- Launch 1: change a setting (dark mode, persisted) ----------
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "settings button not invoked" }
    Start-Sleep -Milliseconds 1800
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::CheckBox)
    $cbs = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
    $cb = $null
    # Current UI: the dark-mode checkbox has no accessible name; the
    # localized "dark mode" label text sits right of it on the same row.
    # Pick the checkbox nearest (same row) to that label.
    $darkLabel = JP @(0x30C0,0x30FC,0x30AF,0x30E2,0x30FC,0x30C9)
    $allEls = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    $labelY = -1
    foreach ($el in $allEls) {
        try { if ($el.Current.Name -like "*$darkLabel*") { $labelY = $el.Current.BoundingRectangle.Y + $el.Current.BoundingRectangle.Height / 2; break } } catch {}
    }
    $bestDy = 1e9
    foreach ($c in $cbs) {
        try {
            if ($c.Current.Name -eq 'dark mode') { $cb = $c; break }
            $cy = $c.Current.BoundingRectangle.Y + $c.Current.BoundingRectangle.Height / 2
            $dy = [Math]::Abs($cy - $labelY)
            if ($dy -lt $bestDy) { $bestDy = $dy; $cb = $c }
        } catch {}
    }
    if ($null -eq $cb -or $bestDy -gt 40) { throw "dark mode checkbox not found" }
    $cb.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    $expectDark = -not [bool]$darkBefore
    $darkPersisted = $false; $darkAfter = $null
    for ($i = 0; $i -lt 20; $i++) {
        try {
            $sj = Get-Content $TestSettings -Raw | ConvertFrom-Json
            $darkAfter = $sj.buttonSettings.darkMode.toggled
            if ([bool]$darkAfter -eq $expectDark) { $darkPersisted = $true; break }
        } catch {}
        Start-Sleep -Milliseconds 500
    }
    $note += "darkBefore=$darkBefore darkAfter=$darkAfter darkPersisted=$darkPersisted"
    if (-not $darkPersisted) { throw "dark mode change did not persist to temp settings.json" }
    Start-Sleep -Milliseconds 800
    [void][Win32T8]::SetForegroundWindow($hwnd)
    Save-FullScreenshot (Shot 'task8-07-settings-dark.png')

    # ---------- Launch 1: clean close (flushes) ----------
    $clickInfo = Click-CloseX $hwnd
    $note += "close1: $clickInfo"
    $exited1 = Wait-Exited $proc 15
    $note += "exitedAfterCleanClose=$exited1 exitCode1=$(try{$proc.ExitCode}catch{'+'})"
    if (-not $exited1) { throw "process did not exit after clean close" }
    $proc = $null

    if (-not (Test-Path $NewHub)) { throw "created .vha2 not found after clean close: $NewHub" }
    $diskJson = Get-Content $NewHub -Raw | ConvertFrom-Json
    $diskImages = @($diskJson.images)
    $note += "diskImagesAfterClose1=$($diskImages.Count) hubName=$($diskJson.hubName)"
    if ($diskImages.Count -ne 2) { throw "on-disk hub does not hold 2 images after clean close" }
    $setJson = Get-Content $TestSettings -Raw | ConvertFrom-Json
    $note += "settingsAfterClose1 dark=$($setJson.buttonSettings.darkMode.toggled) currentVhaFile=$($setJson.appState.currentVhaFile)"
    if ($setJson.appState.currentVhaFile -ne $NewHub) { $note += "WARN currentVhaFile mismatch (not fatal)" }

    # Rewrite our disposable hub's inputDirs to a nonexistent folder so
    # the Launch-2 Play fails harmlessly (Task 7 method); aniota untouched.
    $diskJson.inputDirs.PSObject.Properties | ForEach-Object {
        $_.Value.path = $NonexistentInput
        $_.Value.watch = $false
    }
    $hubText = $diskJson | ConvertTo-Json -Depth 100
    [System.IO.File]::WriteAllText($NewHub, $hubText, (New-Object System.Text.UTF8Encoding($false)))
    $note += "inputDirsRewrittenToNonexistent=1"

    # ---------- Launch 2: reopen NEW hub from disk ----------
    $l2 = Launch-App; $proc = $l2.Proc; $hwnd = $l2.Hwnd; $root = $l2.Root
    $note += "launch2 hwnd=$hwnd pid=$($proc.Id)"
    $dlgCount2 = Open-HubViaDialog $l2 $NewHub
    $note += "reopenDialogs=$dlgCount2"
    $grid2b = Wait-Text $root $NeedleGrid2 15
    $note += "reopenGrid=[$grid2b]"
    if ($null -eq $grid2b) { throw "reopened hub grid still-2 not found" }
    Save-FullScreenshot (Shot 'task8-08-reopen-grid2.png')

    # ---------- Launch 2: forced save failure once ----------
    Break-Hub $NewHub
    [void][Win32T8]::SetForegroundWindow($hwnd)
    $tile2 = Find-TileRect $root
    if ($null -eq $tile2) { throw "reopen grid tile not found" }
    Mouse-Click ([int]($tile2.X + $tile2.Width / 2)) ([int]($tile2.Y + $tile2.Height / 2))
    Start-Sleep -Milliseconds 1000
    $res2 = Test-TextPresent $root '1920'
    $note += "reopenDetailsResPresent=[$res2]"
    if (-not (Invoke-ButtonByName $root $BtnPlay)) { throw "play button not invoked" }
    $dirtyDlg = Wait-Text $root $DlgSaveFail 10
    $unsavedText = $null
    try { $unsavedText = Test-TextPresent $root $NeedleUnsaved } catch {}
    $dirtyConfirmed = ($null -ne $dirtyDlg) -or ($null -ne $unsavedText)
    $note += "dirtyConfirmed=$dirtyConfirmed playFailDialog=[$dirtyDlg] unsavedStatus=[$unsavedText]"
    Save-FullScreenshot (Shot 'task8-09-play-failed.png')
    if (-not $dirtyConfirmed) { throw "Play under broken save produced neither save-failed dialog nor unsaved status" }
    $null = Invoke-ButtonByName $root (JP @(0x9589,0x3058,0x308B))
    Start-Sleep -Milliseconds 500

    $clickInfo2 = Click-CloseX $hwnd
    $note += "closeBroken: $clickInfo2"
    Start-Sleep -Seconds 3
    $proc.Refresh()
    $aliveAfterFail = -not $proc.HasExited
    $visibleAfterFail = [Win32T8]::IsWindowVisible($hwnd)
    try { Save-FullScreenshot (Shot 'task8-10-veto-idle3s.png') } catch {}
    $closeErr = Wait-Text $root $NeedleCloseErr 5
    $note += "vetoIdle alive=$aliveAfterFail visible=$visibleAfterFail closeErrDialog=[$closeErr]"
    if (-not ($aliveAfterFail -and $visibleAfterFail -and $null -ne $closeErr)) {
        throw "forced-failure close did not stay open with error dialog"
    }

    Fix-Hub $NewHub
    $null = Invoke-ButtonByName $root (JP @(0x9589,0x3058,0x308B))
    Start-Sleep -Milliseconds 400
    $clickInfo3 = Click-CloseX $hwnd
    $note += "closeAfterFix: $clickInfo3"
    $exited2 = Wait-Exited $proc 15
    $note += "exitedAfterFix=$exited2"
    if (-not $exited2) { throw "process did not exit after fix + close" }
    $proc = $null

    $finalJson = Get-Content $NewHub -Raw | ConvertFrom-Json
    $sumPlayed = 0; foreach ($im in @($finalJson.images)) { $sumPlayed += [int]$im.timesPlayed }
    $note += "finalDiskImages=$(@($finalJson.images).Count) sumTimesPlayed=$sumPlayed"
    if (@($finalJson.images).Count -ne 2) { throw "final on-disk hub does not hold 2 images" }
    if ($sumPlayed -lt 1) { throw "close-after-fix save did not persist Play increment" }

    # ---------- Originals guard (after) ----------
    $spikeShaAfter = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
    $vcHubShaAfter = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaAfter = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "spikeShaAfter=$spikeShaAfter unchanged=$($spikeShaAfter -eq $spikeShaBefore) vcHubShaAfter=$vcHubShaAfter unchanged=$($vcHubShaAfter -eq $vcHubShaBefore) vcSettingsShaAfter=$vcSettingsShaAfter unchanged=$($vcSettingsShaAfter -eq $vcSettingsShaBefore)"
    if ($spikeShaAfter -ne $KnownHubSha) { throw "ORIGINAL spike hub SHA changed!" }
    if ($vcHubShaAfter -ne $KnownHubSha) { throw "ORIGINAL visual-check2 hub SHA changed!" }
    if ($vcSettingsShaAfter -ne $vcSettingsShaBefore) { throw "ORIGINAL visual-check2 settings.json SHA changed!" }

    $pass = $true
} catch {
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
    # Restore a broken hub replacement for forensics if we died mid-leg.
    if ((Test-Path $Stash) -and (Test-Path $NewHub)) {
        try { Fix-Hub $NewHub } catch {}
    }
}

$entry = [ordered]@{ journey = 'task8-e2e'; pass = $pass; notes = ($note -join '; ') }
$line = $entry | ConvertTo-Json -Compress
Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
Write-Output $line
Write-Output "SUMMARY pass=$pass"
if ($pass) { exit 0 } else { exit 1 }
