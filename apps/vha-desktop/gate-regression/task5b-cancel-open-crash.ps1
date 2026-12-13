# Task 5b: cancel-an-import -> header "open hub" APPCRASH repro.
# Flow (one trial per invocation):
#   verify source (exactly 2 mp4s) -> clean output -> launch ->
#   wizard fill (name/source/output via rfd dialogs) -> Create ->
#   tight-poll header cancel during extraction -> click cancel ->
#   wait importing cleared (+ settle) -> click header open-hub ->
#   variant "confirm": pick the spike hub file in the dialog;
#   variant "esc": press Esc in the dialog ->
#   poll process exit (crash?) -> if alive, clean close via X.
# Outcome line: SUMMARY outcome=CRASHED|SURVIVED|FAILED ...
# Exit codes: 0 = survived + clean close, 2 = crashed after open-hub,
#             1 = any other failure (automation miss, timeout, ...).
# App stdout/stderr are redirected to a per-trial log under
# %TEMP%\opencode\task5b-logs\ for post-mortem grepping.
# REPRO NOTE (pre-fix): the crash needs -WizardMidImport (open the
# wizard mid-import, like task5-fix1-smoke, so screen=Wizard at
# cancel/open time) + settle >= ~2s: with screen already Home the
# pre-fix open-hub handler's screen.set(Home) schedules no render
# wake and the bug stays latent. Pre-fix with -WizardMidImport:
# esc 2/2 and confirm 1/1 crashed (exit 101, dioxus arena
# "RefCell already borrowed" panic via reentrant dispatch during
# the sync rfd modal loop); without it, trials survived.
param(
    [ValidateSet('confirm', 'esc')]
    [string]$Variant = 'confirm',
    [int]$SettleSeconds = 2,
    [int]$CancelDelayMs = 0,
    [switch]$WizardMidImport,
    [switch]$SkipCancel,
    [switch]$FreshOpen,
    [int]$PostDialogPollSeconds = 10
)
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$BtnCancel   = JP @(0x53D6,0x308A,0x8FBC,0x307F,0x3092,0x30AD,0x30E3,0x30F3,0x30BB,0x30EB)
$HubName     = 'dioxus test hub'
$NeedleGrid1 = 'rendering 0..1 of 1'   # spike hub holds exactly 1 image

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-spike-videos'
$OutDir   = Join-Path $env:TEMP 'opencode\dioxus-test-hub-out-5b'
$SpikeHub = Join-Path $env:TEMP 'opencode\dioxus-spike-hub\gerrardon.vha2'
$WindowTitle = 'Video Hub App 3'
$Stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$LogDir = Join-Path $env:TEMP 'opencode\task5b-logs'
New-Item -ItemType Directory -Path $LogDir -Force | Out-Null
$AppOut = Join-Path $LogDir "app-$Stamp-$Variant.out.log"
$AppErr = Join-Path $LogDir "app-$Stamp-$Variant.err.log"
$Shot01 = Join-Path $PSScriptRoot "task5b-$Variant-01-after-cancel.png"
$Shot02 = Join-Path $PSScriptRoot "task5b-$Variant-02-after-open.png"

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECTF5b { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32F5b {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECTF5b rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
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
    $inv = $matches[$index].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $inv.Invoke()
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
        try {
            $n = $el.Current.Name
            if ($n -and $n.Contains($needle)) { return $n }
        } catch {}
    }
    return $null
}

function Set-EditValue($root, [string]$editName, [string]$text) {
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ControlTypeProperty, [System.Windows.Automation.ControlType]::Edit)
    $edits = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $cond)
    foreach ($e in $edits) {
        if ($e.Current.Name -eq $editName) {
            try {
                $vp = $e.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
                $vp.SetValue($text)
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

function Get-DialogWindows([int]$pid_) {
    # Top-level #32770 dialogs owned by the given process (rfd/IFileDialog).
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

function Pick-FolderViaDialog([string]$path, [int]$pid_) {
    # Async (off-thread) dialogs can take a moment to appear: wait for
    # the dialog window, focus it, then type the path.
    $dlg = $null
    for ($i = 0; $i -lt 24; $i++) {
        $ds = @(Get-DialogWindows $pid_)
        if ($ds.Count -ge 1) { $dlg = $ds[0]; break }
        Start-Sleep -Milliseconds 500
    }
    if ($null -ne $dlg) {
        try { $dlg.SetFocus() } catch {}
        $dh = [IntPtr]$dlg.Current.NativeWindowHandle
        if ($dh -ne [IntPtr]::Zero) { [void][Win32F5b]::SetForegroundWindow($dh) }
    }
    Start-Sleep -Milliseconds 400
    [System.Windows.Forms.SendKeys]::SendWait($path)
    Start-Sleep -Milliseconds 600
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Milliseconds 1500
    if (@(Get-DialogWindows $pid_).Count -ge 1) {
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 1000
    }
    return "sent"
}

function Mouse-Move([int]$x, [int]$y) {
    [void][Win32F5b]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}

function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32F5b]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32F5b]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}

function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECTF5b
    [void][Win32F5b]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

function Wait-ProcessExit($proc, [int]$seconds) {
    for ($i = 0; $i -lt ($seconds * 4); $i++) {
        $proc.Refresh()
        if ($proc.HasExited) { return $true }
        Start-Sleep -Milliseconds 250
    }
    $proc.Refresh()
    return $proc.HasExited
}

$note = @()
$outcome = 'FAILED'
$exitCodeSeen = $null
$proc = $null
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }
    $srcFiles = @(Get-ChildItem $SrcDir -File)
    $mp4s = @($srcFiles | Where-Object { $_.Extension -eq '.mp4' })
    $note += "srcFiles=$($srcFiles.Count) mp4s=$($mp4s.Count)"
    if ($srcFiles.Count -ne 2 -or $mp4s.Count -ne 2) { throw "source folder does not hold exactly 2 mp4s" }
    if (Test-Path $OutDir) { Remove-Item $OutDir -Recurse -Force }
    New-Item -ItemType Directory -Path $OutDir | Out-Null
    $origShaBefore = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
    $note += "origShaBefore=$origShaBefore"

    $env:RUST_BACKTRACE = '1'
    $env:RUST_LIB_BACKTRACE = '1'
    $proc = Start-Process -FilePath $Exe -PassThru -RedirectStandardOutput $AppOut -RedirectStandardError $AppErr
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $proc.Refresh()
        if ($proc.HasExited) { throw "app exited during launch, code=$($proc.ExitCode)" }
        if ($proc.MainWindowTitle -eq $WindowTitle) { $hwnd = $proc.MainWindowHandle }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
    $note += "hwnd=$hwnd pid=$($proc.Id) variant=$Variant settle=${SettleSeconds}s"

    [void][Win32F5b]::SetForegroundWindow($hwnd)
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    $ready = $false
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
            $ready = (Test-ButtonEnabled $root $BtnWizard)
        } catch {}
    }
    if (-not $ready) { throw "wizard header button not ready" }

    if (-not $FreshOpen) {
    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked" }
    Start-Sleep -Milliseconds 1200
    $setHow = Set-EditValue $root $AriaHubName $HubName
    $note += "hubNameSet=$setHow"
    Start-Sleep -Milliseconds 600

    $selectButtons = @(Find-ButtonsByName $root $BtnSelect)
    if ($selectButtons.Count -lt 1) { throw "source folder button not found" }
    $sorted = @($selectButtons | Sort-Object { $_.Current.BoundingRectangle.Y })
    $sorted[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1800
    $pick1 = Pick-FolderViaDialog $SrcDir $proc.Id
    $note += "sourcePick=$pick1"
    Start-Sleep -Milliseconds 1500

    $changeButtons = @(Find-ButtonsByName $root $BtnChange)
    if ($changeButtons.Count -lt 1) { throw "output folder button not found" }
    $sortedDesc = @($changeButtons | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending)
    $sortedDesc[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1800
    $pick2 = Pick-FolderViaDialog $OutDir $proc.Id
    $note += "outputPick=$pick2"
    Start-Sleep -Milliseconds 1500
    if (-not (Test-ButtonEnabled $root $BtnCreate)) { throw "Create not enabled after fill" }

    # Submit, then TIGHT-POLL for the header cancel button.
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $cancelSightings = 0
    for ($i = 0; $i -lt 240; $i++) {
        try {
            $cancels = @(Find-ButtonsByName $root $BtnCancel)
            if ($cancels.Count -gt 0) { $cancelSightings++; break }
            $g = Test-TextPresent $root 'rendering 0..2 of 2'
            if ($g) { break }
        } catch {}
        Start-Sleep -Milliseconds 200
    }
    $note += "cancelSightings=$cancelSightings pollElapsedMs=$($sw.ElapsedMilliseconds)"
    if ($cancelSightings -eq 0) { throw "header cancel never observed (extraction finished before poll?)" }
    if ($CancelDelayMs -gt 0) {
        Start-Sleep -Milliseconds $CancelDelayMs
        $stageTxt = $null
        foreach ($st in @('importingMeta', 'importingScreenshots', 'scanningFaces')) {
            try { $t = Test-TextPresent $root $st; if ($t) { $stageTxt = $t } } catch {}
        }
        $note += "cancelDelayMs=$CancelDelayMs stageAtCancel=[$stageTxt] atMs=$($sw.ElapsedMilliseconds)"
        $proc.Refresh()
        if ($proc.HasExited) { throw "process exited during cancel delay, code=$($proc.ExitCode)" }
        if (@(Find-ButtonsByName $root $BtnCancel).Count -lt 1) { throw "cancel button gone after delay (extraction already done?)" }
    }

    if ($SkipCancel) {
        # Control: let the import finish (grid 0..2), then go straight
        # to the open-hub trigger below.
        $gridDone = $null
        for ($i = 0; $i -lt 180 -and $null -eq $gridDone; $i++) {
            Start-Sleep -Milliseconds 500
            try { $gridDone = Test-TextPresent $root 'rendering 0..2 of 2' } catch {}
            $proc.Refresh()
            if ($proc.HasExited) { throw "process exited during no-cancel import, code=$($proc.ExitCode)" }
        }
        $note += "skipCancel gridDone=[$gridDone] atMs=$($sw.ElapsedMilliseconds)"
        if ($null -eq $gridDone) { throw "no-cancel import never reached grid 0..2" }
        if ($WizardMidImport) {
            if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub header not invoked (control)" }
            Start-Sleep -Milliseconds 600
            $note += "wizardMidImport=$WizardMidImport (control)"
        }
        Start-Sleep -Seconds $SettleSeconds
        $proc.Refresh()
        $note += "aliveAfterImportSettle=$(-not $proc.HasExited)"
        if ($proc.HasExited) { throw "process exited during control settle, code=$($proc.ExitCode)" }
        Save-FullScreenshot $Shot01
        $note += "shot01=$Shot01"
    } else {
    [void][Win32F5b]::SetForegroundWindow($hwnd)
    if ($WizardMidImport) {
        # Mirror task5-fix1-smoke: open the wizard mid-import (screen=Wizard
        # at cancel/open time), assert Create disabled, then cancel.
        if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub header not invoked during import" }
        Start-Sleep -Milliseconds 600
        $createDuring = Test-ButtonEnabled $root $BtnCreate
        $note += "wizardMidImport=$WizardMidImport createEnabledDuringImport=$createDuring"
    }
    if (-not (Invoke-ButtonByName $root $BtnCancel)) { throw "header cancel not invoked" }
    $note += "cancelInvokedAtMs=$($sw.ElapsedMilliseconds)"
    $proc.Refresh()
    if ($proc.HasExited) { throw "process exited right after cancel click, code=$($proc.ExitCode)" }

    # Wait until importing cleared (header cancel gone), then settle.
    $cleared = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            if (@(Find-ButtonsByName $root $BtnCancel).Count -eq 0) { $cleared = $true; break }
        } catch {}
        $proc.Refresh()
        if ($proc.HasExited) { throw "process exited while waiting for cancel to clear, code=$($proc.ExitCode)" }
    }
    $note += "importingCleared=$cleared"
    if (-not $cleared) { throw "cancel button never cleared (importing stuck)" }
    Start-Sleep -Seconds $SettleSeconds
    $proc.Refresh()
    $note += "aliveAfterCancelSettle=$(-not $proc.HasExited)"
    if ($proc.HasExited) { throw "process exited during post-cancel settle, code=$($proc.ExitCode)" }
    Save-FullScreenshot $Shot01
    $note += "shot01=$Shot01"
    } # end cancel branch
    } # end import branch (skipped when -FreshOpen)

    # --- THE TRIGGER: header open-hub in the same process ---
    $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub header button not invoked" }
    $note += "openHubInvokedAtMs=$($sw.ElapsedMilliseconds)"
    Start-Sleep -Milliseconds 1800
    $proc.Refresh()
    $note += "aliveAfterOpenClick=$(-not $proc.HasExited)"
    $dlgs = @(Get-DialogWindows $proc.Id)
    $note += "dialogsAfterOpenClick=$($dlgs.Count)"
    foreach ($d in $dlgs) { $note += "dialogTitle=[$($d.Current.Name)] class=[$($d.Current.ClassName)]" }

    # Focus the DIALOG (not the main window) so keystrokes land in it.
    $dlgHwnd = [IntPtr]::Zero
    if ($dlgs.Count -ge 1) {
        try { $dlgs[0].SetFocus() } catch {}
        $dlgHwnd = [IntPtr]$dlgs[0].Current.NativeWindowHandle
        if ($dlgHwnd -ne [IntPtr]::Zero) { [void][Win32F5b]::SetForegroundWindow($dlgHwnd) }
    }
    $note += "dialogHwnd=$dlgHwnd fg=$([Win32F5b]::GetForegroundWindow())"
    Start-Sleep -Milliseconds 500

    if ($Variant -eq 'esc') {
        [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
        $note += "escSentAtMs=$($sw.ElapsedMilliseconds)"
    } else {
        # confirm: type the spike hub path into the file dialog.
        [System.Windows.Forms.SendKeys]::SendWait($SpikeHub)
        Start-Sleep -Milliseconds 600
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        Start-Sleep -Milliseconds 1200
        [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
        $note += "confirmPathSentAtMs=$($sw.ElapsedMilliseconds)"
    }

    # Poll for dialog close + process exit.
    $dialogClosed = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 500
        $proc.Refresh()
        if ($proc.HasExited) { break }
        if (@(Get-DialogWindows $proc.Id).Count -eq 0) { $dialogClosed = $true; break }
    }
    $note += "dialogClosedAfterAction=$dialogClosed"

    $exited = Wait-ProcessExit $proc $PostDialogPollSeconds
    $proc.Refresh()
    $note += "aliveAfterDialogAction=$(-not $exited)"
    if ($exited) {
        $exitCodeSeen = $proc.ExitCode
        $outcome = 'CRASHED'
        $note += "exitCodeAfterOpen=$exitCodeSeen hex=0x{0:X8}" -f ([uint32]$exitCodeSeen)
    } else {
        # Responsive? open-hub button still discoverable.
        $aliveUI = $false
        try {
            $root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
            $aliveUI = @(Find-ButtonsByName $root $BtnHome).Count -ge 1
        } catch {}
        $visible = [Win32F5b]::IsWindowVisible($hwnd)
        $gridText = $null
        if ($Variant -eq 'confirm') {
            for ($i = 0; $i -lt 20 -and $null -eq $gridText; $i++) {
                Start-Sleep -Milliseconds 500
                try { $gridText = Test-TextPresent $root $NeedleGrid1 } catch {}
                $proc.Refresh()
                if ($proc.HasExited) { break }
            }
        }
        $note += "windowVisible=$visible uiResponsive=$aliveUI gridText=[$gridText]"
        Save-FullScreenshot $Shot02
        $note += "shot02=$Shot02"
        $proc.Refresh()
        if ($proc.HasExited) {
            $exitCodeSeen = $proc.ExitCode
            $outcome = 'CRASHED'
            $note += "exitCodeLate=$exitCodeSeen hex=0x{0:X8}" -f ([uint32]$exitCodeSeen)
        } elseif ($Variant -eq 'confirm' -and $null -eq $gridText) {
            $outcome = 'FAILED'
            $note += "confirm variant: spike-hub grid text never appeared (automation miss?)"
        } else {
            # Clean close.
            $clickInfo = Click-CloseX $hwnd
            $note += "close: $clickInfo"
            $closed = Wait-ProcessExit $proc 10
            $note += "exitedAfterCleanClose=$closed"
            if ($closed) {
                $exitCodeSeen = $proc.ExitCode
                $note += "cleanCloseExitCode=$exitCodeSeen hex=0x{0:X8}" -f ([uint32]$exitCodeSeen)
                if ($exitCodeSeen -eq 0) { $outcome = 'SURVIVED' } else { $outcome = 'CRASHED' }
            } else {
                $outcome = 'FAILED'
                $note += "process did not exit after clean close"
            }
        }
    }

    $origShaAfter = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
    $note += "origShaAfter=$origShaAfter unchanged=$($origShaAfter -eq $origShaBefore)"
    if ($origShaAfter -ne '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B') {
        $note += "WARNING spike hub SHA differs from known value"
        if ($outcome -eq 'SURVIVED') { $outcome = 'FAILED' }
    }
} catch {
    $note += "EXCEPTION: $_"
    if ($outcome -eq 'CRASHED') { } else { $outcome = 'FAILED' }
} finally {
    if ($proc) {
        try {
            $proc.Refresh()
            if (-not $proc.HasExited) {
                $note += "cleanup: killing pid $($proc.Id)"
                Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {}
    }
}

$note += "appOutLog=$AppOut"
$note += "appErrLog=$AppErr"
Write-Output ($note -join '; ')
Write-Output "SUMMARY outcome=$outcome variant=$Variant exitCode=$exitCodeSeen"
if ($outcome -eq 'SURVIVED') { exit 0 } elseif ($outcome -eq 'CRASHED') { exit 2 } else { exit 1 }
