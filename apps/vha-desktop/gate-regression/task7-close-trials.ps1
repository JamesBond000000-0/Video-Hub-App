# Task 7 (Phase 2 MVP shell): production close-path GUI verification.
# Modes:
#   X           dirty (hub save broken) -> X -> idle 3s no-input (alive +
#               stored-hwnd visible + core error dialog) -> fix hub ->
#               X -> saves (timesPlayed persisted) + exits. 20 trials.
#   TrayNormal  dirty -> fix hub -> tray Quit -> saves + exits. 10 trials.
#   TrayBroken  dirty + broken hub -> tray Quit -> stays + error dialog ->
#               fix hub -> tray Quit -> saves + exits. 10 trials.
#   Clean       not dirty -> X -> exits immediately, hub file untouched. 3 trials.
# Dirty injection (reliable, production path): a FRESH trial hub copy under
# %TEMP%\opencode\task7-trials (inputDirs path rewritten to a nonexistent
# folder so Play's launch fails harmlessly and aniota is never touched);
# the hub file is then replaced by a directory of the same name, which
# makes core hub::save fail deterministically ("Cannot back up").
# Play (details button) increments timesPlayed, the save-on-change fails,
# the shell dialog + "visible but unsaved" status confirm dirty=true.
# Fixing = remove the directory, restore the stashed file.
# Evidence per trial is appended as JSONL to task7-out/; screenshots go to
# %TEMP%\opencode\task7-shots. Outcome classes: PASS / APP_FAIL (app
# assertion failed) / AUTO_FAIL (automation could not drive the UI;
# re-runnable, recorded separately).
param(
    [ValidateSet('X', 'TrayNormal', 'TrayBroken', 'Clean')]
    [string]$Mode = 'X',
    [int]$Trials = 20,
    [int]$StartAt = 1
)
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPlay     = JP @(0x518D,0x751F)
$DlgSaveFail = JP @(0x30A8,0x30E9,0x30FC) # error dialog heading (verified 2026-12-26 screenshot; body text is not reliably UIA-named)
$NeedleRender = 'rendering 0..1 of 1'
$NeedleCloseErr = 'Changes could not be saved'
$NeedleUnsaved = 'visible but unsaved'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$SpikeHub = Join-Path $env:TEMP 'opencode\dioxus-spike-hub\gerrardon.vha2'
$TrialBase = Join-Path $env:TEMP 'opencode\task7-trials'
$ShotDir  = Join-Path $env:TEMP 'opencode\task7-shots'
$LogDir   = Join-Path $env:TEMP 'opencode\task7-logs'
$OutDir   = Join-Path $PSScriptRoot 'task7-out'
$ResultsJsonl = Join-Path $OutDir "task7-$Mode-results.jsonl"
$WindowTitle = 'Video Hub App 3'
# Tray geometry on this desktop (1920x1080), re-measured in Task 7
# exploration (the Phase 1 spike coords were stale): the dioxus
# helix icon sits in the overflow flyout's FIRST slot at ~(1425,930)
# (do not confuse with the app's taskbar button further left, which
# shows the same helix bitmap); the chevron is at ~(1525,1052); the
# opened Quit menu rect measured from pixels is x1416-1564,
# y899-928 (center ~(1490,914)) with "Quit" glyph dark pixels at
# x1471-1496, y909-925 (the pixel-verification band below).
$ChevronX = 1525; $ChevronY = 1052
$TrayX = 1425; $TrayY = 930
$QuitX = 1490; $QuitY = 914
$NonexistentInput = Join-Path $env:TEMP 'opencode\task7-nonexistent-input'

New-Item -ItemType Directory -Force -Path $ShotDir, $LogDir, $OutDir, $TrialBase | Out-Null
if (Test-Path $NonexistentInput) { Remove-Item $NonexistentInput -Recurse -Force }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT7 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T7 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT7 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class WinEnumT7 {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT7X rect);
    public struct RECT7X { public int Left; public int Top; public int Right; public int Bottom; }
    public static bool OverflowOpen() {
        bool found = false;
        EnumWindows(delegate(IntPtr hWnd, IntPtr lParam) {
            if (!IsWindowVisible(hWnd)) return true;
            RECT7X r; if (!GetWindowRect(hWnd, out r)) return true;
            var cls = new StringBuilder(256); GetClassName(hWnd, cls, 256);
            if (cls.ToString() == "TopLevelWindowForOverflowXamlIsland"
                && r.Left <= 1425 && 1425 <= r.Right && r.Top <= 930 && 930 <= r.Bottom) {
                found = true;
                return false;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@

function Save-FullScreenshot([string]$path) {
    $vs = [System.Windows.Forms.SystemInformation]::VirtualScreen
    $bmp = New-Object System.Drawing.Bitmap $vs.Width, $vs.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($vs.X, $vs.Y, 0, 0, $bmp.Size)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

function Save-Crop([string]$path, [int]$x, [int]$y, [int]$w, [int]$h) {
    $bmp = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}

function Get-Buttons($root) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
    return $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
}

function Invoke-ButtonByName($root, [string]$name) {
    foreach ($b in (Get-Buttons $root)) {
        if ($b.Current.Name -eq $name -or $b.Current.Name.Contains($name)) {
            $inv = $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
            $inv.Invoke()
            return $true
        }
    }
    return $false
}

function Test-TextPresent($root, [string]$needle) {
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) {
        try {
            $n = $el.Current.Name
            if ($n -and $n.Contains($needle)) { return $n }
        } catch {}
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

function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T7]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}

function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32T7]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T7]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}

function Click-At([int]$x, [int]$y, [bool]$right) {
    [void][Win32T7]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 250
    if ($right) {
        [Win32T7]::mouse_event(0x0008, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 100
        [Win32T7]::mouse_event(0x0010, 0, 0, 0, [UIntPtr]::Zero)
    } else {
        [Win32T7]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 100
        [Win32T7]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    }
    Start-Sleep -Milliseconds 150
}

function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT7
    [void][Win32T7]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

function Wait-Exited($proc, [int]$seconds) {
    for ($i = 0; $i -lt ($seconds * 4); $i++) {
        $proc.Refresh()
        if ($proc.HasExited) { return $true }
        Start-Sleep -Milliseconds 250
    }
    $proc.Refresh()
    return $proc.HasExited
}

function Get-DialogWindows([int]$pid_) {
    $out = @()
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $children = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $children) {
        try {
            if ($el.Current.ProcessId -eq $pid_ -and $el.Current.ClassName -eq '#32770') { $out += $el }
        } catch {}
    }
    return $out
}

function Find-TileRect($root) {
    # Poll: the tile image element appears only after thumbnail load and
    # its UIA type/size vary with the current grid rendering. Accept the
    # largest clickable-looking element below the "rendering ..." text.
    for ($attempt = 0; $attempt -lt 40; $attempt++) {
        $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
        $gridTop = 0
        foreach ($el in $all) {
            try {
                $n = $el.Current.Name
                if ($n -match '^rendering') { $gridTop = $el.Current.BoundingRectangle.Bottom; break }
            } catch {}
        }
        $best = $null; $bestArea = 0
        foreach ($el in $all) {
            try {
                $ct = $el.Current.ControlType.ProgrammaticName
                if ($ct -match 'Image|Button|Group') {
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

function Test-OverflowOpen {
    try { return [WinEnumT7]::OverflowOpen() } catch { return $false }
}

function Ensure-OverflowOpen([string]$tag) {
    try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
    Start-Sleep -Milliseconds 350
    for ($i = 0; $i -lt 8 -and (Test-OverflowOpen); $i++) { Start-Sleep -Milliseconds 250 }
    for ($attempt = 1; $attempt -le 6; $attempt++) {
        if (Test-OverflowOpen) { return $true }
        Click-At $ChevronX $ChevronY $false
        Start-Sleep -Milliseconds 1100
        try { Save-Crop (Join-Path $ShotDir "$tag-overflow-crop.png") 1375 885 270 125 } catch {}
    }
    return $false
}

function Count-QuitTextPixels {
    # "Quit" glyph band measured on screen x1465..1500, y905..925;
    # crop origin (1380,880) -> crop coords x85..120, y25..45. With
    # the menu closed this band covers light flyout background and
    # red-icon pixels (R>=110), neither matching the predicate; the
    # helix icon (dark bars) sits left of the band.
    $tmp = Join-Path $ShotDir 'quittext-probe.png'
    Save-Crop $tmp 1380 880 200 60
    $bmp = [System.Drawing.Bitmap]::FromFile($tmp)
    $cnt = 0
    for ($y = 25; $y -le 45; $y++) {
        for ($x = 85; $x -le 120; $x++) {
            $c = $bmp.GetPixel($x, $y)
            if ($c.R -lt 110 -and $c.G -lt 110 -and $c.B -lt 130) { $cnt++ }
        }
    }
    $bmp.Dispose()
    return $cnt
}

function TrayQuit([string]$tag, $proc) {
    if (-not (Ensure-OverflowOpen $tag)) { throw "overflow not verified open" }
    $menuDark = 0
    for ($menuTry = 1; $menuTry -le 3; $menuTry++) {
        Click-At $TrayX $TrayY $true
        Start-Sleep -Milliseconds 900
        $menuDark = Count-QuitTextPixels
        Write-Host "MENU[$tag] try=$menuTry darkTextPixels=$menuDark"
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-menu-try$menuTry.png") } catch {}
        if ($menuDark -gt 8) { break }
        try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
        Start-Sleep -Milliseconds 400
        if (-not (Ensure-OverflowOpen "$tag-r$menuTry")) { throw "overflow not verified open on menu retry" }
    }
    if ($menuDark -le 8) { throw "tray menu did not open after right-click retries" }
    try { Save-FullScreenshot (Join-Path $ShotDir "$tag-menu-full.png") } catch {}
    try { Save-Crop (Join-Path $ShotDir "$tag-menu-crop.png") 1350 800 350 230 } catch {}
    for ($try = 1; $try -le 3; $try++) {
        Click-At $QuitX $QuitY $false
        Start-Sleep -Milliseconds 800
        if ($proc) { try { $proc.Refresh(); if ($proc.HasExited) { Write-Host "QUIT[$tag] process exited"; break } } catch {} }
        # The menu is still demonstrably open only if its white
        # background corner (screen ~1425,905) is bright AND the
        # glyph band is dark. (Dark pixels alone false-positive once
        # the flyout closes over the black window behind it.)
        $stillOpen = $false
        try {
            $tmp = Join-Path $ShotDir 'quittext-probe.png'
            Save-Crop $tmp 1380 880 200 60
            $bmp = [System.Drawing.Bitmap]::FromFile($tmp)
            $corner = $bmp.GetPixel(45, 25)
            $bmp.Dispose()
            $dark = Count-QuitTextPixels
            $stillOpen = ($corner.R -gt 235 -and $corner.G -gt 235 -and $corner.B -gt 235) -and ($dark -gt 8)
            Write-Host "QUIT[$tag] try=$try after-click corner=($($corner.R),$($corner.G),$($corner.B)) dark=$dark stillOpen=$stillOpen"
        } catch { Write-Host "QUIT[$tag] try=$try probe err: $_" }
        if (-not $stillOpen) { break }
        Write-Host "QUIT[$tag] menu still open; retrying click"
    }
    try { Save-FullScreenshot (Join-Path $ShotDir "$tag-after-quit-full.png") } catch {}
}

function Break-Hub([string]$hubFile, [string]$stash) {
    Move-Item $hubFile $stash -Force
    New-Item -ItemType Directory -Path $hubFile | Out-Null
}

function Fix-Hub([string]$hubFile, [string]$stash) {
    if (Test-Path $hubFile) { Remove-Item $hubFile -Recurse -Force }
    Move-Item $stash $hubFile -Force
}

function Read-TimesPlayed([string]$hubFile) {
    try {
        $j = Get-Content $hubFile -Raw | ConvertFrom-Json
        return [int]$j.images[0].timesPlayed
    } catch { return -1 }
}

function Dismiss-ErrorDialog($root) {
    Start-Sleep -Milliseconds 600
    try { return Invoke-ButtonByName $root (JP @(0x9589,0x3058,0x308B)) } catch { return $false }
}

$origSha = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
Write-Output "origSpikeSha=$origSha exe=$Exe mode=$Mode trials=$Trials startAt=$StartAt"
if ($origSha -ne '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B') {
    Write-Output "WARNING: spike hub SHA differs from known value before trials"
}

$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
$counts = @{ PASS = 0; APP_FAIL = 0; AUTO_FAIL = 0 }

for ($trial = $StartAt; $trial -lt $StartAt + $Trials; $trial++) {
    $tag = "{0}-{1:D2}" -f $Mode.ToLower(), $trial
    $trialRoot = Join-Path $TrialBase $tag
    $portable = Join-Path $trialRoot 'portable'
    $hubDir = Join-Path $trialRoot 'hub'
    $hubFile = Join-Path $hubDir 'gerrardon.vha2'
    $stash = Join-Path $hubDir 'gerrardon.stash.vha2'
    $appOut = Join-Path $LogDir "app-$tag.out.log"
    $appErr = Join-Path $LogDir "app-$tag.err.log"
    $note = @()
    $outcome = 'AUTO_FAIL'
    $appFail = $false
    $proc = $null
    $hwnd = [IntPtr]::Zero
    $hubCopyShaBefore = $null
    $timesPlayedAfter = $null
    $idleOk = $null; $aliveAfterFail = $null; $visibleAfterFail = $null
    $dialogAfterFail = $null; $exitedAfterFix = $null; $dirtyConfirmed = $null
    try {
        if (Test-Path $trialRoot) { Remove-Item $trialRoot -Recurse -Force }
        New-Item -ItemType Directory -Force -Path $portable, $hubDir | Out-Null
        # Seed the UI language: a fresh portable dir defaults to English,
        # which breaks this script's Japanese button-name needles.
        [System.IO.File]::WriteAllText((Join-Path $portable 'settings.json'), '{"appState":{"language":"ja"}}', (New-Object System.Text.UTF8Encoding($false)))
        # Fresh trial hub copy; rewrite inputDirs to a nonexistent folder
        # (Play launch then fails harmlessly; aniota is never referenced).
        $hubJson = Get-Content $SpikeHub -Raw | ConvertFrom-Json
        $hubJson.inputDirs.'0'.path = $NonexistentInput
        $hubJson.inputDirs.'0'.watch = $false
        $hubJson.images[0].timesPlayed = 0
        # BOM-free UTF-8: PS5.1 Set-Content -Encoding UTF8 writes a BOM
        # that core's JSON parser rejects ("expected value at line 1").
        $hubText = $hubJson | ConvertTo-Json -Depth 100
        [System.IO.File]::WriteAllText($hubFile, $hubText, (New-Object System.Text.UTF8Encoding($false)))
        $hubCopyShaBefore = (Get-FileHash $hubFile -Algorithm SHA256).Hash
        $note += "trialHubShaBefore=$hubCopyShaBefore"

        $env:PORTABLE_EXECUTABLE_DIR = $portable
        $proc = Start-Process -FilePath $Exe -PassThru -RedirectStandardOutput $appOut -RedirectStandardError $appErr
        for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
            Start-Sleep -Milliseconds 250
            $proc.Refresh()
            if ($proc.HasExited) { throw "app exited during launch, code=$($proc.ExitCode)" }
            if ($proc.MainWindowTitle -eq $WindowTitle) { $hwnd = $proc.MainWindowHandle }
        }
        if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
        $note += "hwnd=$hwnd pid=$($proc.Id)"

        [void][Win32T7]::SetForegroundWindow($hwnd)
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
        $ready = $false
        for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
            Start-Sleep -Milliseconds 500
            try {
                $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
                $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
                $ready = ($names -contains $BtnHome) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings)
            } catch {}
        }
        if (-not $ready) { throw "header buttons not ready" }
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-01-start.png") } catch {}

        # Open the trial hub copy via the native file dialog.
        if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub button not invoked" }
        Start-Sleep -Milliseconds 1800
        $dlgs = @(Get-DialogWindows $proc.Id)
        $note += "dialogsAfterOpenClick=$($dlgs.Count)"
        if ($dlgs.Count -ge 1) {
            try { [void][Win32T7]::SetForegroundWindow([IntPtr]$dlgs[0].Current.NativeWindowHandle) } catch {}
        }
        Start-Sleep -Milliseconds 400
        [System.Windows.Forms.SendKeys]::SendWait($hubFile)
        Start-Sleep -Milliseconds 400
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 500
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-02-dialog.png") } catch {}

        $renderText = Wait-Text $root $NeedleRender 12
        $note += "renderText=[$renderText]"
        if ($null -eq $renderText) { throw "grid rendering label not found after hub open" }
        try { Save-FullScreenshot (Join-Path $ShotDir "$tag-03-grid.png") } catch {}

        if ($Mode -eq 'Clean') {
            $clickInfo = Click-CloseX $hwnd
            $note += "cleanClose: $clickInfo"
            $exitedAfterFix = Wait-Exited $proc 10
            $timesPlayedAfter = Read-TimesPlayed $hubFile
            $shaAfter = (Get-FileHash $hubFile -Algorithm SHA256).Hash
            $note += "exited=$exitedAfterFix timesPlayed=$timesPlayedAfter hubShaUnchanged=$($shaAfter -eq $hubCopyShaBefore)"
            if (-not $exitedAfterFix) { $appFail = $true; $note += "APP: clean close did not exit" }
            elseif ($shaAfter -ne $hubCopyShaBefore) { $appFail = $true; $note += "APP: clean close rewrote the hub file" }
            elseif ($timesPlayedAfter -ne 0) { $appFail = $true; $note += "APP: clean close changed timesPlayed" }
        } else {
            # Break the hub save, then Play: increment + save-on-change
            # fails -> dirty=true with the shell error dialog visible.
            Break-Hub $hubFile $stash
            [void][Win32T7]::SetForegroundWindow($hwnd)
            $tile = Find-TileRect $root
            if ($null -eq $tile) { throw "grid tile image not found via UIA" }
            Mouse-Click ([int]($tile.X + $tile.Width / 2)) ([int]($tile.Y + $tile.Height / 2))
            Start-Sleep -Milliseconds 1000
            $resText = Test-TextPresent $root '1920'
            $note += "detailsResPresent=[$resText]"
            if (-not (Invoke-ButtonByName $root $BtnPlay)) { throw "play button not invoked" }
            $dlgText = Wait-Text $root $DlgSaveFail 10
            $unsavedText = $null
            try { $unsavedText = Test-TextPresent $root $NeedleUnsaved } catch {}
            $dirtyConfirmed = ($null -ne $dlgText) -or ($null -ne $unsavedText)
            $note += "dirtyConfirmed=$dirtyConfirmed playFailDialog=[$dlgText] unsavedStatus=[$unsavedText]"
            try { Save-FullScreenshot (Join-Path $ShotDir "$tag-04-play-failed.png") } catch {}
            if (-not $dirtyConfirmed) {
                $appFail = $true
                $note += "APP: Play under broken save produced neither save-failed dialog nor unsaved status"
                throw "dirty not confirmed (app assertion)"
            }
            $dismissed = Dismiss-ErrorDialog $root
            $note += "playFailDialogDismissed=$dismissed"
            Start-Sleep -Milliseconds 500

            if ($Mode -eq 'X') {
                $clickInfo = Click-CloseX $hwnd
                $note += "close1: $clickInfo"
                Start-Sleep -Seconds 3
                $proc.Refresh()
                $aliveAfterFail = -not $proc.HasExited
                $visibleAfterFail = [Win32T7]::IsWindowVisible($hwnd)
                try { Save-FullScreenshot (Join-Path $ShotDir "$tag-05x-idle3s.png") } catch {}
                $dialogAfterFail = Wait-Text $root $NeedleCloseErr 3
                $idleOk = $aliveAfterFail -and $visibleAfterFail -and ($null -ne $dialogAfterFail)
                $note += "idle3s alive=$aliveAfterFail visible=$visibleAfterFail closeErrDialog=[$dialogAfterFail] idleOk=$idleOk"
                if (-not $idleOk) { $appFail = $true; $note += "APP: X veto idle assertion failed" }
                Fix-Hub $hubFile $stash
                $null = Dismiss-ErrorDialog $root
                Start-Sleep -Milliseconds 400
                $clickInfo2 = Click-CloseX $hwnd
                $note += "close2: $clickInfo2"
                $exitedAfterFix = Wait-Exited $proc 10
                $timesPlayedAfter = Read-TimesPlayed $hubFile
                $note += "exitedAfterFix=$exitedAfterFix timesPlayed=$timesPlayedAfter"
                if (-not $exitedAfterFix) { $appFail = $true; $note += "APP: X after fix did not exit" }
                elseif ($timesPlayedAfter -lt 1) { $appFail = $true; $note += "APP: close save did not persist increment" }
            } elseif ($Mode -eq 'TrayNormal') {
                Fix-Hub $hubFile $stash
                TrayQuit $tag $proc
                $exitedAfterFix = Wait-Exited $proc 10
                $timesPlayedAfter = Read-TimesPlayed $hubFile
                $note += "exitedAfterTrayQuit=$exitedAfterFix timesPlayed=$timesPlayedAfter"
                if (-not $exitedAfterFix) { $appFail = $true; $note += "APP: tray Quit after fix did not exit" }
                elseif ($timesPlayedAfter -lt 1) { $appFail = $true; $note += "APP: tray quit save did not persist increment" }
            } elseif ($Mode -eq 'TrayBroken') {
                TrayQuit "$tag-q1" $proc
                Start-Sleep -Seconds 2
                $proc.Refresh()
                $aliveAfterFail = -not $proc.HasExited
                $visibleAfterFail = [Win32T7]::IsWindowVisible($hwnd)
                try { Save-FullScreenshot (Join-Path $ShotDir "$tag-05t-after-failed-quit.png") } catch {}
                $dialogAfterFail = Wait-Text $root $NeedleCloseErr 3
                $idleOk = $aliveAfterFail -and $visibleAfterFail -and ($null -ne $dialogAfterFail)
                $note += "afterFailedQuit alive=$aliveAfterFail visible=$visibleAfterFail closeErrDialog=[$dialogAfterFail] stayOk=$idleOk"
                if (-not $idleOk) { $appFail = $true; $note += "APP: tray Quit under broken save did not stay with error dialog" }
                $null = Dismiss-ErrorDialog $root
                Fix-Hub $hubFile $stash
                Start-Sleep -Milliseconds 400
                TrayQuit "$tag-q2" $proc
                $exitedAfterFix = Wait-Exited $proc 10
                $timesPlayedAfter = Read-TimesPlayed $hubFile
                $note += "exitedAfterFixQuit=$exitedAfterFix timesPlayed=$timesPlayedAfter"
                if (-not $exitedAfterFix) { $appFail = $true; $note += "APP: tray Quit after fix did not exit" }
                elseif ($timesPlayedAfter -lt 1) { $appFail = $true; $note += "APP: tray quit save did not persist increment" }
            }
        }

        if ($appFail) { $outcome = 'APP_FAIL' }
        else { $outcome = 'PASS' }
    } catch {
        $note += "EXCEPTION: $_"
        if ($appFail) { $outcome = 'APP_FAIL' } else { $outcome = 'AUTO_FAIL' }
    } finally {
        $env:PORTABLE_EXECUTABLE_DIR = $prevPortable
        if ($proc) {
            try {
                $proc.Refresh()
                if (-not $proc.HasExited) {
                    $note += "cleanup: killing pid $($proc.Id)"
                    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
                    Start-Sleep -Milliseconds 500
                }
            } catch {}
        }
        try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
        Start-Sleep -Milliseconds 400
        # Ensure a broken hub replacement is restored for forensics/disk.
        if ((Test-Path $stash) -and (Test-Path $hubFile)) {
            try { Fix-Hub $hubFile $stash } catch {}
        }
    }
    $counts[$outcome]++
    $entry = [ordered]@{
        mode = $Mode; trial = $trial; outcome = $outcome
        dirtyConfirmed = $dirtyConfirmed
        aliveAfterFail = $aliveAfterFail; visibleAfterFail = $visibleAfterFail
        closeErrDialog = $dialogAfterFail; idleOk = $idleOk
        exitedAfterFix = $exitedAfterFix; timesPlayedAfter = $timesPlayedAfter
        hubCopyShaBefore = $hubCopyShaBefore
        notes = ($note -join '; ')
    }
    $line = $entry | ConvertTo-Json -Compress
    Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
    Write-Output $line
    Start-Sleep -Seconds 1
}

$env:PORTABLE_EXECUTABLE_DIR = $prevPortable
$origShaAfter = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
Write-Output "SUMMARY mode=$Mode pass=$($counts.PASS) appFail=$($counts.APP_FAIL) autoFail=$($counts.AUTO_FAIL) origSpikeShaUnchanged=$($origShaAfter -eq $origSha) origSpikeShaAfter=$origShaAfter"
