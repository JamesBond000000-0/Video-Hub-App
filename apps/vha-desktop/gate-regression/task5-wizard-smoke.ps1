# Task 5 (Phase 2 MVP shell): GUI proof for the new-hub wizard + import.
# Flow: verify source folder holds exactly the 2 approved mp4s -> clean
# output dir -> launch -> New Hub -> type hub name -> pick source folder
# (dialog: type path + Enter; output prefills with the same path) ->
# pick output folder -> screenshot filled wizard -> Create -> wait for
# grid "rendering 0..2 of 2" (scan/import completes, hub auto-opens) ->
# verify .vha2 + 2 thumbnails -> hash .vha2 -> submit SAME name again ->
# hub-exists dialog + Create re-enabled (please-fix-hub-name) -> hash
# unchanged -> original spike hub SHA unchanged -> close app.
# Japanese names built from codepoints (PS 5.1 encoding-safe).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$HubName     = 'dioxus test hub'
$NeedleGrid  = 'rendering 0..2 of 2'
$NeedleDup   = 'Hub already exists with this name'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$SrcDir   = Join-Path $env:TEMP 'opencode\dioxus-spike-videos'
$OutDir   = Join-Path $env:TEMP 'opencode\dioxus-test-hub-out'
$SpikeHub = Join-Path $env:TEMP 'opencode\dioxus-spike-hub\gerrardon.vha2'
$WindowTitle = 'Video Hub App 3'

function Shot([string]$name) { return (Join-Path $PSScriptRoot $name) }
$Shot01 = Shot 'task5-01-start.png'
$Shot02 = Shot 'task5-02-wizard-empty.png'
$Shot03 = Shot 'task5-03-source-dialog.png'
$Shot04 = Shot 'task5-04-source-chosen.png'
$Shot05 = Shot 'task5-05-wizard-filled.png'
$Shot06 = Shot 'task5-06-progress.png'
$Shot07 = Shot 'task5-07-grid.png'
$Shot08 = Shot 'task5-08-duplicate-dialog.png'
$Shot09 = Shot 'task5-09-after-duplicate.png'

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT5 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T5 {
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT5 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll", EntryPoint="mouse_event")] public static extern void mouse_event_wheel(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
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

function Test-FolderDialogOpen {
    $dlgTitle = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x30FC,0x306E,0x9078,0x629E)
    $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
    $cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $dlgTitle)
    $dlg = $rootEl.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
    return ($null -ne $dlg)
}

function Pick-FolderViaDialog([string]$path) {
    # rfd folder picker: typing a path + Enter navigates INTO the
    # folder; a second Enter confirms it via the default
    # (select-folder) button. Verified by probe 2026-12-14.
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

function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T5]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}

function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32T5]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T5]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}

function Scroll-ToTop([IntPtr]$hwnd) {
    $r = New-Object RECT5
    [void][Win32T5]::GetWindowRect($hwnd, [ref]$r)
    Mouse-Move ([int](($r.Left + $r.Right) / 2)) ([int](($r.Top + $r.Bottom) / 2))
    for ($i = 0; $i -lt 12; $i++) {
        [Win32T5]::mouse_event_wheel(0x0800, 0, 0, 7864320, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 120
    }
    Start-Sleep -Milliseconds 500
}

function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT5
    [void][Win32T5]::GetWindowRect($hwnd, [ref]$r)
    $x = $r.Right - 24
    $y = $r.Top + 20
    Mouse-Click $x $y
    return "x=$x y=$y rect=($($r.Left),$($r.Top))-($($r.Right),$($r.Bottom))"
}

$note = @()
$pass = $false
$proc = $null
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }

    # Source folder must contain EXACTLY the 2 approved mp4s.
    $srcFiles = @(Get-ChildItem $SrcDir -File)
    $mp4s = @($srcFiles | Where-Object { $_.Extension -eq '.mp4' })
    $note += "srcFiles=$($srcFiles.Count) mp4s=$($mp4s.Count)"
    foreach ($f in $srcFiles) { $note += "srcFile=$($f.Name)" }
    if ($srcFiles.Count -ne 2 -or $mp4s.Count -ne 2) { throw "source folder does not hold exactly 2 mp4s" }

    # Clean output dir.
    if (Test-Path $OutDir) { Remove-Item $OutDir -Recurse -Force }
    New-Item -ItemType Directory -Path $OutDir | Out-Null
    $note += "outDirCleaned=$OutDir"

    $origShaBefore = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
    $note += "origShaBefore=$origShaBefore"

    $proc = Start-Process -FilePath $Exe -PassThru
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 80 -and $hwnd -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 250
        $proc.Refresh()
        if ($proc.MainWindowTitle -eq $WindowTitle) { $hwnd = $proc.MainWindowHandle }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "no MainWindowHandle with title '$WindowTitle'" }
    $note += "hwnd=$hwnd pid=$($proc.Id)"

    [void][Win32T5]::SetForegroundWindow($hwnd)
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
    Start-Sleep -Milliseconds 400
    Save-FullScreenshot $Shot01
    $note += "shot01=$Shot01"

    # Open the wizard.
    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked" }
    Start-Sleep -Milliseconds 1200
    Save-FullScreenshot $Shot02
    $note += "shot02=$Shot02 createEnabledBeforeFill=$(Test-ButtonEnabled $root $BtnCreate)"

    # Step 1: hub name.
    $setHow = Set-EditValue $root $AriaHubName $HubName
    $note += "hubNameSet=$setHow value=$HubName"
    Start-Sleep -Milliseconds 600

    # Step 2: source folder. Both folder buttons read the same label
    # while empty; the topmost (smallest Y) is the source button.
    $selectButtons = @(Find-ButtonsByName $root $BtnSelect)
    $note += "selectButtonsFound=$($selectButtons.Count)"
    if ($selectButtons.Count -lt 1) { throw "source folder button not found" }
    $sorted = @($selectButtons | Sort-Object { $_.Current.BoundingRectangle.Y })
    $inv = $sorted[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
    $inv.Invoke()
    Start-Sleep -Milliseconds 1800
    Save-FullScreenshot $Shot03
    $note += "shot03=$Shot03"
    $pick1 = Pick-FolderViaDialog $SrcDir
    $note += "sourcePick=$pick1"
    Start-Sleep -Milliseconds 1500

    $srcText = $null
    for ($i = 0; $i -lt 20 -and $null -eq $srcText; $i++) {
        try { $srcText = Test-TextPresent $root $SrcDir } catch {}
        if ($null -eq $srcText) { Start-Sleep -Milliseconds 400 }
    }
    $note += "sourcePathShown=[$srcText]"
    if ($null -eq $srcText) { throw "source path not shown after folder pick" }
    Save-FullScreenshot $Shot04
    $note += "shot04=$Shot04 (output prefilled with source path expected)"

    # Step 3: output folder. The source prefill already filled the
    # output path, so both folder buttons now read the "change"
    # label; the output button is the bottom-most of the two.
    $changeButtons = @(Find-ButtonsByName $root $BtnChange)
    $note += "changeButtonsFound=$($changeButtons.Count)"
    $outputInvoked = $false
    if ($changeButtons.Count -ge 1) {
        $sortedDesc = @($changeButtons | Sort-Object { $_.Current.BoundingRectangle.Y } -Descending)
        $sortedDesc[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $outputInvoked = $true
    } elseif (Invoke-ButtonByName $root $BtnSelect) {
        $outputInvoked = $true
    }
    if (-not $outputInvoked) { throw "output folder button not invoked" }
    Start-Sleep -Milliseconds 1800
    $pick2 = Pick-FolderViaDialog $OutDir
    $note += "outputPick=$pick2"
    Start-Sleep -Milliseconds 1500

    $outText = Test-TextPresent $root $OutDir
    $note += "outputPathShown=[$outText]"
    if ($null -eq $outText) { throw "output path not shown after folder pick" }
    $createEnabled = Test-ButtonEnabled $root $BtnCreate
    $note += "createEnabledAfterFill=$createEnabled"
    if (-not $createEnabled) { throw "Create button not enabled after fill" }
    [void][Win32T5]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 400
    Save-FullScreenshot $Shot05
    $note += "shot05=$Shot05"

    # Step 6: create -> import -> auto-open on Home with 2 items.
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked" }
    $note += "createInvoked=1"
    $progressShot = $false
    $gridText = $null
    for ($i = 0; $i -lt 240 -and $null -eq $gridText; $i++) {
        Start-Sleep -Milliseconds 1000
        try { $gridText = Test-TextPresent $root $NeedleGrid } catch {}
        if (-not $progressShot -and $i -ge 3) {
            Save-FullScreenshot $Shot06
            $progressShot = $true
            $note += "shot06=$Shot06"
        }
    }
    $note += "gridText=[$gridText]"
    if ($null -eq $gridText) { throw "grid with 2 items never appeared" }
    # Wait for thumbnail extraction to land on disk so the grid
    # screenshot shows rendered thumbs, then scroll back to top.
    $thumbDirEarly = Join-Path $OutDir "vha-$HubName\thumbnails"
    for ($i = 0; $i -lt 60; $i++) {
        $early = @()
        if (Test-Path $thumbDirEarly) { $early = @(Get-ChildItem $thumbDirEarly -Filter *.jpg) }
        if ($early.Count -ge 2) { break }
        Start-Sleep -Milliseconds 1000
    }
    $note += "thumbsReadyEarly=$($early.Count)"
    Start-Sleep -Milliseconds 2000
    [void][Win32T5]::SetForegroundWindow($hwnd)
    Scroll-ToTop $hwnd
    Save-FullScreenshot $Shot07
    $note += "shot07=$Shot07"

    # On-disk results.
    $hubFile = Join-Path $OutDir "$HubName.vha2"
    $thumbDir = Join-Path $OutDir "vha-$HubName\thumbnails"
    $hubExists = Test-Path $hubFile
    $thumbs = @()
    if (Test-Path $thumbDir) { $thumbs = @(Get-ChildItem $thumbDir -Filter *.jpg) }
    $note += "hubFileExists=$hubExists hubFile=$hubFile thumbs=$($thumbs.Count) thumbDir=$thumbDir"
    if (-not $hubExists) { throw "created .vha2 not found" }
    if ($thumbs.Count -ne 2) { throw "expected 2 thumbnails, found $($thumbs.Count)" }
    $hubShaBefore = (Get-FileHash $hubFile -Algorithm SHA256).Hash
    $note += "hubShaAfterImport=$hubShaBefore"

    # Duplicate submit: same name again -> hub-exists dialog, Create
    # re-enabled via please-fix-hub-name, existing file untouched.
    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked (duplicate round)" }
    Start-Sleep -Milliseconds 1200
    $createEnabled2 = Test-ButtonEnabled $root $BtnCreate
    $note += "createEnabledOnRevisit=$createEnabled2"
    if (-not $createEnabled2) { throw "Create not enabled on wizard revisit (fields lost?)" }
    if (-not (Invoke-ButtonByName $root $BtnCreate)) { throw "create button not invoked (duplicate round)" }
    $dupText = $null
    for ($i = 0; $i -lt 30 -and $null -eq $dupText; $i++) {
        Start-Sleep -Milliseconds 500
        try { $dupText = Test-TextPresent $root $NeedleDup } catch {}
    }
    $note += "duplicateDialogText=[$dupText]"
    if ($null -eq $dupText) { throw "hub-exists dialog never appeared" }
    [void][Win32T5]::SetForegroundWindow($hwnd)
    Scroll-ToTop $hwnd
    Save-FullScreenshot $Shot08
    $note += "shot08=$Shot08"
    if (-not (Invoke-ButtonByName $root (JP @(0x9589,0x3058,0x308B)))) { $note += "okButtonInvoke=0" } else { $note += "okButtonInvoke=1" }
    Start-Sleep -Milliseconds 1000
    $createEnabled3 = Test-ButtonEnabled $root $BtnCreate
    $note += "createEnabledAfterDuplicate=$createEnabled3"
    if (-not $createEnabled3) { throw "Create still disabled after duplicate (please-fix-hub-name unhandled)" }
    Save-FullScreenshot $Shot09
    $note += "shot09=$Shot09"

    $hubShaAfter = (Get-FileHash $hubFile -Algorithm SHA256).Hash
    $note += "hubShaAfterDuplicate=$hubShaAfter unchanged=$($hubShaAfter -eq $hubShaBefore)"
    if ($hubShaAfter -ne $hubShaBefore) { throw "existing .vha2 was overwritten by duplicate submit!" }

    $origShaAfter = (Get-FileHash $SpikeHub -Algorithm SHA256).Hash
    $note += "origShaAfter=$origShaAfter unchanged=$($origShaAfter -eq $origShaBefore)"
    if ($origShaAfter -ne $origShaBefore) { throw "ORIGINAL spike hub SHA changed!" }
    if ($origShaAfter -ne '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B') {
        throw "ORIGINAL spike hub SHA differs from known 2BBF... value"
    }

    $clickInfo = Click-CloseX $hwnd
    $note += "close: $clickInfo"
    $exited = $false
    for ($i = 0; $i -lt 40; $i++) {
        $proc.Refresh()
        if ($proc.HasExited) { $exited = $true; break }
        Start-Sleep -Milliseconds 250
    }
    $note += "exitedAfterCleanClose=$exited"
    if (-not $exited) { throw "process did not exit after clean close" }

    $pass = $true
} catch {
    $note += "EXCEPTION: $_"
    $pass = $false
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

Write-Output ($note -join '; ')
Write-Output "SUMMARY pass=$pass"
if ($pass) { exit 0 } else { exit 1 }
