# Task 2: tray Quit GUI verification for dioxus-spike.
# Scenarios (brief Step 4 + controller resolutions):
#   a) normal save dir + dirty -> tray Quit -> process exits, spike-state.json updated
#   b) dirty + broken save dir -> tray Quit -> process alive, window visible,
#      "save failed on tray quit" error shown; fix dir -> tray Quit -> exits
#   c) X-close with broken save dir -> tray-icon left-click -> window visible+focused
# Tray geometry (learned by exploration screenshots on this desktop, 1920x1080):
#   The default Dioxus tray icon (DNA helix) is NOT in the visible notification
#   area; it sits in the overflow flyout behind the chevron (^) at ~(1492,1053).
#   Overflow tray icon center (1398,922) (TrayIconEvent rect 1373,897 50x50);
#   right-click menu "Quit" item rect was (1398,894,135x26) via UIA in
#   exploration -> click center (1468,906). Flyout open-state is verified at
#   runtime by Win32 enumeration of TopLevelWindowForOverflowXamlIsland so a
#   stale flyout state cannot send clicks into whatever window is behind.
#   (UIA discovery of the Quit MenuItem from script processes was unreliable
#   in trials; fixed coordinates + menu-open screenshots + process/state
#   assertions are used instead.)
# Buttons via UIA InvokePattern in document order (as Task 1):
#   0 hub, 1 import, 2 dummy-5000, 3 make-dirty, 4 break-save-dir, 5 fix-save-dir
$ErrorActionPreference = 'Continue'

# Preserved from the SDD workspace for Phase 1B gate regression (see README.md in this
# directory). Only the path references below were adjusted; trial logic is unchanged.
$SpikeDir = Split-Path $PSScriptRoot -Parent
$Exe = Join-Path $SpikeDir 'target\debug\dioxus-spike.exe'
$OutDir = Join-Path $PSScriptRoot 'task2-out'
$ShotDir = Join-Path $OutDir 'task2-shots'
$StateFile = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-out\spike-state.json'
$ResultsJsonl = Join-Path $OutDir 'task2-trial-results.jsonl'
New-Item -ItemType Directory -Force -Path $ShotDir | Out-Null
if (Test-Path $ResultsJsonl) { Remove-Item $ResultsJsonl -Force }

$ChevronX = 1492; $ChevronY = 1053
# Tray icon center from the TrayIconEvent rect logged by the app
# (rect 1373,897 50x50 -> center 1398,922). Overflow presence is verified
# by Win32 enumeration of Explorer's TopLevelWindowForOverflowXamlIsland
# window (293x143 @1353,877 when open; absent when closed) because the
# overflow icons are not exposed as UIA buttons.
$TrayX = 1398; $TrayY = 922

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT2 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T2 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT2 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@
Add-Type @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class WinEnumT2 {
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECTX rect);
    public struct RECTX { public int Left; public int Top; public int Right; public int Bottom; }
    public static bool OverflowOpen() {
        bool found = false;
        EnumWindows(delegate(IntPtr hWnd, IntPtr lParam) {
            if (!IsWindowVisible(hWnd)) return true;
            RECTX r; if (!GetWindowRect(hWnd, out r)) return true;
            var cls = new StringBuilder(256); GetClassName(hWnd, cls, 256);
            if (cls.ToString() == "TopLevelWindowForOverflowXamlIsland"
                && r.Left <= 1398 && 1398 <= r.Right && r.Top <= 922 && 922 <= r.Bottom) {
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

function Click-At([int]$x, [int]$y, [bool]$right) {
    [void][Win32T2]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 250
    if ($right) {
        [Win32T2]::mouse_event(0x0008, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 100
        [Win32T2]::mouse_event(0x0010, 0, 0, 0, [UIntPtr]::Zero)
    } else {
        [Win32T2]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 100
        [Win32T2]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    }
    Start-Sleep -Milliseconds 150
}

function Get-Buttons($root) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Button)
    return $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
}

function Invoke-ButtonByIndex($root, [int]$index) {
    $btns = Get-Buttons $root
    if ($index -ge $btns.Count) { return $false }
    $inv = $btns[$index].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $inv.Invoke()
    return $true
}

function Find-TextLike($root, [string]$pattern) {
    $all = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    foreach ($el in $all) {
        try {
            $n = $el.Current.Name
            if ($n -and $n -like $pattern) { return $n }
        } catch {}
    }
    return $null
}

function Test-OverflowOpen {
    try { return [WinEnumT2]::OverflowOpen() } catch { Write-Host "Test-OverflowOpen err: $_"; return $false }
}

# Quit menu item geometry: UIA rect measured in exploration as
# (1398,894,135x26) and (1401,893,135x26) -> center (1468,906). UIA menu-item
# discovery from script processes proved unreliable (found in interactive
# sessions, not found from the trial script), so the click uses this fixed
# center after the menu-open screenshot; process/state assertions plus the
# screenshot are the evidence that the click activated the item.
$QuitX = 1468; $QuitY = 906

function Ensure-OverflowOpen([string]$tag) {
    # ESC first so any open flyout/menu is dismissed deterministically, then
    # open the overflow via the chevron and verify the flyout window exists
    # (Win32 enum) before returning. Returns $true/$false.
    try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
    Start-Sleep -Milliseconds 350
    # Wait until the flyout is really closed (close animation finished) so
    # the chevron click below deterministically opens rather than toggles.
    for ($i = 0; $i -lt 8 -and (Test-OverflowOpen); $i++) { Start-Sleep -Milliseconds 250 }
    for ($attempt = 1; $attempt -le 6; $attempt++) {
        if (Test-OverflowOpen) {
            Write-Host "OVERFLOW[$tag] attempt=$attempt verified open"
            return $true
        }
        Write-Host "OVERFLOW[$tag] attempt=$attempt not open; clicking chevron"
        Click-At $ChevronX $ChevronY $false
        Start-Sleep -Milliseconds 1100
        try { Save-Crop (Join-Path $ShotDir "$tag-overflow-crop.png") 1375 885 270 125 } catch {}
    }
    Write-Host "OVERFLOW[$tag] FAILED to verify overflow open"
    return $false
}

function Count-QuitTextPixels {
    # Screenshot the Quit text band and count dark pixels. The menu item text
    # "Quit" occupies roughly x1444-1466,y902-913 when the menu is open; the
    # flyout background behind it is uniformly light when the menu is closed.
    $tmp = Join-Path $ShotDir 'quittext-probe.png'
    Save-Crop $tmp 1380 880 200 60
    $bmp = [System.Drawing.Bitmap]::FromFile($tmp)
    $cnt = 0
    # band in crop coords: screen (1435..1485, 898..918) -> crop (55..105, 18..38)
    for ($y = 18; $y -le 38; $y++) {
        for ($x = 55; $x -le 105; $x++) {
            $c = $bmp.GetPixel($x, $y)
            if ($c.R -lt 110 -and $c.G -lt 110 -and $c.B -lt 130) { $cnt++ }
        }
    }
    $bmp.Dispose()
    return $cnt
}

function TrayQuit([string]$tag, [IntPtr]$hwnd, $proc) {
    # Verify the overflow flyout is open (Win32), right-click the tray icon,
    # screenshot the open menu, then click the Quit item center. Synthetic
    # menu clicks occasionally fail to dispatch, so verify the menu closed
    # (Quit text gone) or the process exited; retry the click only while the
    # menu is still demonstrably open.
    if (-not (Ensure-OverflowOpen $tag)) { throw "overflow not verified open" }
    # Right-click until the Quit text is actually present (menu open),
    # verified by pixel count in the text band. Synthetic right-clicks on
    # the overflow icon occasionally fail to open the menu.
    $menuDark = 0
    for ($menuTry = 1; $menuTry -le 3; $menuTry++) {
        Click-At $TrayX $TrayY $true
        Start-Sleep -Milliseconds 900
        $menuDark = Count-QuitTextPixels
        Write-Host "MENU[$tag] try=$menuTry darkTextPixels=$menuDark"
        if ($menuDark -gt 8) { break }
        try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
        Start-Sleep -Milliseconds 400
        if (-not (Ensure-OverflowOpen "$tag-r$menuTry")) { throw "overflow not verified open on menu retry" }
    }
    if ($menuDark -le 8) { throw "tray menu did not open after right-click retries" }
    try { Save-FullScreenshot (Join-Path $ShotDir "$tag-menu-full.png") } catch {}
    try { Save-Crop (Join-Path $ShotDir "$tag-menu-crop.png") 1350 800 350 230 } catch {}
    for ($try = 1; $try -le 3; $try++) {
        Write-Host "QUIT[$tag] try=$try clicking fixed center $QuitX,$QuitY"
        Click-At $QuitX $QuitY $false
        Start-Sleep -Milliseconds 800
        if ($proc) { try { $proc.Refresh(); if ($proc.HasExited) { Write-Host "QUIT[$tag] process exited"; break } } catch {} }
        $dark = Count-QuitTextPixels
        Write-Host "QUIT[$tag] after click darkTextPixels=$dark"
        if ($dark -le 8) { Write-Host "QUIT[$tag] menu closed (item activated)"; break }
        Write-Host "QUIT[$tag] menu still open; retrying click"
    }
    try { Save-FullScreenshot (Join-Path $ShotDir "$tag-after-quit-full.png") } catch {}
}

function TrayLeftClick([string]$tag) {
    if (-not (Ensure-OverflowOpen $tag)) { throw "overflow not verified open" }
    Click-At $TrayX $TrayY $false
    Start-Sleep -Milliseconds 1000
    try { Save-FullScreenshot (Join-Path $ShotDir "$tag-after-tray-leftclick-full.png") } catch {}
}

function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT2
    [void][Win32T2]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    Click-At $x $y $false
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

function Launch-Spike([ref]$procRef, [ref]$hwndRef, [ref]$rootRef, [System.Collections.ArrayList]$note) {
    if (Test-Path $StateFile) { Remove-Item $StateFile -Force }
    $proc = Start-Process -FilePath $Exe -PassThru
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $proc.Refresh()
        if ($proc.MainWindowTitle -eq 'Dioxus App') { $hwnd = $proc.MainWindowHandle }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle" }
    $note.Add("hwnd=$hwnd pid=$($proc.Id)") | Out-Null
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $ready = $false
    for ($i = 0; $i -lt 40 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 250
        try { if ((Get-Buttons $root).Count -ge 6) { $ready = $true } } catch {}
    }
    if (-not $ready) { throw "buttons not ready" }
    $btnNames = @()
    foreach ($b in (Get-Buttons $root)) { $btnNames += $b.Current.Name }
    $note.Add("buttons=[$($btnNames -join ' | ')]") | Out-Null
    $procRef.Value = $proc; $hwndRef.Value = $hwnd; $rootRef.Value = $root
}

function Cleanup-Proc($proc, [System.Collections.ArrayList]$note) {
    if ($proc) {
        try {
            $proc.Refresh()
            if (-not $proc.HasExited) {
                $note.Add("cleanup: killing pid $($proc.Id)") | Out-Null
                Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
    try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
    Start-Sleep -Milliseconds 300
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

function Read-State {
    if (Test-Path $StateFile) { return [System.IO.File]::ReadAllText($StateFile) }
    return $null
}

$results = @()

# ---------- Scenario A: normal save dir + dirty -> tray Quit exits + saves ----------
$note = New-Object System.Collections.ArrayList
$passA = $false; $exitedA = $false; $stateA = $null; $dirtyA = $null
$proc = $null
try {
    $p = $null; $h = [IntPtr]::Zero; $r = $null
    Launch-Spike ([ref]$p) ([ref]$h) ([ref]$r) $note
    $proc = $p; $hwnd = $h; $root = $r
    if (-not (Invoke-ButtonByIndex $root 3)) { throw "dirty button (idx3) not invoked" }
    Start-Sleep -Milliseconds 500
    $dirtyA = Find-TextLike $root 'dirty:*'
    $note.Add("dirtyText=[$dirtyA]") | Out-Null
    TrayQuit 'a' $hwnd $proc
    $exitedA = Wait-Exited $proc 10
    $stateA = Read-State
    $note.Add("exitedA=$exitedA state=[$stateA]") | Out-Null
    $passA = $exitedA -and ($stateA -like '*spike-close-save*')
} catch { $note.Add("EXCEPTION: $_") | Out-Null; $passA = $false }
finally { Cleanup-Proc $proc $note }
$results += [ordered]@{ scenario = 'a-normal-dirty-tray-quit'; pass = [bool]$passA; exited = $exitedA; dirtyText = $dirtyA; stateContent = $stateA; notes = ($note -join '; ') }

# ---------- Scenario B: broken save dir -> tray Quit stays -> fix -> tray Quit exits ----------
$note = New-Object System.Collections.ArrayList
$passB = $false; $aliveAfterFail = $null; $visibleAfterFail = $null; $errorTextB = $null
$exitedB = $false; $stateB = $null
$proc = $null
try {
    $p = $null; $h = [IntPtr]::Zero; $r = $null
    Launch-Spike ([ref]$p) ([ref]$h) ([ref]$r) $note
    $proc = $p; $hwnd = $h; $root = $r
    if (-not (Invoke-ButtonByIndex $root 3)) { throw "dirty button (idx3) not invoked" }
    Start-Sleep -Milliseconds 400
    if (-not (Invoke-ButtonByIndex $root 4)) { throw "break button (idx4) not invoked" }
    Start-Sleep -Milliseconds 400
    TrayQuit 'b1' $hwnd $proc
    Start-Sleep -Seconds 2
    $proc.Refresh()
    $aliveAfterFail = -not $proc.HasExited
    $visibleAfterFail = [Win32T2]::IsWindowVisible($hwnd)
    try { Save-FullScreenshot (Join-Path $ShotDir 'b-after-failed-quit-full.png') } catch {}
    try { $errorTextB = Find-TextLike $root '*close error*' } catch { $errorTextB = $null }
    if ($null -eq $errorTextB) { try { $errorTextB = Find-TextLike $root '*save failed*' } catch {} }
    $note.Add("aliveAfterFail=$aliveAfterFail visibleAfterFail=$visibleAfterFail errorText=[$errorTextB]") | Out-Null
    $failOk = $aliveAfterFail -and $visibleAfterFail -and ($errorTextB -like '*save failed on tray quit*')
    if (-not (Invoke-ButtonByIndex $root 5)) { throw "fix button (idx5) not invoked" }
    Start-Sleep -Milliseconds 500
    TrayQuit 'b2' $hwnd $proc
    $exitedB = Wait-Exited $proc 10
    $stateB = Read-State
    $note.Add("exitedB=$exitedB state=[$stateB]") | Out-Null
    $passB = $failOk -and $exitedB -and ($stateB -like '*spike-close-save*')
} catch { $note.Add("EXCEPTION: $_") | Out-Null; $passB = $false }
finally { Cleanup-Proc $proc $note }
$results += [ordered]@{ scenario = 'b-broken-then-fixed-tray-quit'; pass = [bool]$passB; aliveAfterFail = $aliveAfterFail; visibleAfterFail = $visibleAfterFail; errorText = $errorTextB; exitedAfterFix = $exitedB; stateContent = $stateB; notes = ($note -join '; ') }

# ---------- Scenario C: X-close (broken) -> tray left-click shows window ----------
$note = New-Object System.Collections.ArrayList
$passC = $false; $aliveAfterX = $null; $visibleBeforeTray = $null; $visibleAfterTray = $null; $foregroundAfterTray = $null
$proc = $null
try {
    $p = $null; $h = [IntPtr]::Zero; $r = $null
    Launch-Spike ([ref]$p) ([ref]$h) ([ref]$r) $note
    $proc = $p; $hwnd = $h; $root = $r
    if (-not (Invoke-ButtonByIndex $root 3)) { throw "dirty button (idx3) not invoked" }
    Start-Sleep -Milliseconds 400
    if (-not (Invoke-ButtonByIndex $root 4)) { throw "break button (idx4) not invoked" }
    Start-Sleep -Milliseconds 400
    $clickInfo = Click-CloseX $hwnd
    $note.Add("closeX: $clickInfo") | Out-Null
    Start-Sleep -Seconds 2
    $proc.Refresh()
    $aliveAfterX = -not $proc.HasExited
    $visibleBeforeTray = [Win32T2]::IsWindowVisible($hwnd)
    try { Save-FullScreenshot (Join-Path $ShotDir 'c-after-x-before-tray-full.png') } catch {}
    $note.Add("aliveAfterX=$aliveAfterX visibleBeforeTray=$visibleBeforeTray") | Out-Null
    TrayLeftClick 'c'
    $visibleAfterTray = [Win32T2]::IsWindowVisible($hwnd)
    $fg = [Win32T2]::GetForegroundWindow()
    $foregroundAfterTray = ($fg -eq $hwnd)
    $note.Add("visibleAfterTray=$visibleAfterTray foregroundAfterTray=$foregroundAfterTray fg=$fg hwnd=$hwnd") | Out-Null
    # Pass = alive, and window visible+focused after tray left-click.
    # visibleBeforeTray is recorded honestly: if Task 1's reshow already restored
    # it, the tray click is still the final show+focus action in this sequence.
    $passC = $aliveAfterX -and $visibleAfterTray -and $foregroundAfterTray
} catch { $note.Add("EXCEPTION: $_") | Out-Null; $passC = $false }
finally { Cleanup-Proc $proc $note }
$results += [ordered]@{ scenario = 'c-x-hide-then-tray-leftclick'; pass = [bool]$passC; aliveAfterX = $aliveAfterX; visibleBeforeTray = $visibleBeforeTray; visibleAfterTray = $visibleAfterTray; foregroundAfterTray = $foregroundAfterTray; notes = ($note -join '; ') }

foreach ($entry in $results) {
    $line = $entry | ConvertTo-Json -Compress
    Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
    Write-Output $line
}
$passCount = @($results | Where-Object { $_.pass }).Count
Write-Output "SUMMARY pass=$passCount fail=$($results.Count - $passCount)"
