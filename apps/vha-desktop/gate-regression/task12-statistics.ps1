# Task 12 (Phase 3 slice 4): GUI verification of the Statistics screen
# on throwaway fixture COPIES.
#
# Journey (expected values computed by THIS script from each copy's
# on-disk .vha2 -- durations, fileSizes, numOfFolders,
# screenshotSettings -- with the same rounding rules as
# statistics.rs, NOT hardcoded):
#   Launch 1 (fixture COPY 1, 1 image; copy .vha2 inputDirs rewritten
#   to exactly the designated dioxus-spike-videos dir and asserted
#   pre-launch; app runs against a fresh temp portable settings COPY
#   via PORTABLE_EXECUTABLE_DIR):
#     open copy -> Statistics nav -> assert General rows
#     (folders/files), Extraction rows (preview px, thumbs wording
#     per screenshotSettings.fixed, clips no-extract wording when
#     clipSnippets=0 with the clip rows hidden), and length/size
#     rows (all equal the single computed value) -> screenshot ->
#     clean X close.
#   Launch 2 (2-item hub built by the wizard from the 2 designated
#   spike-video copies ONLY, output fresh temp):
#     Statistics -> assert distinct min/max/total/average length and
#     size rows equal the script-computed expectations from the
#     hub2 .vha2 on disk -> screenshot -> clean X close.
#   Launch 3: reopen hub2 from disk -> Statistics asserts again
#   (characterizes the after-wizard folders row: if the in-memory
#   wizard hub shows the template numOfFolders=0 while disk says 1,
#   that single row is recorded as a FAIL gate with screenshot
#   evidence -- not fixed here -- and this leg proves whether the
#   reopened-from-disk value is correct).
# Rendering gate: the `table > tr` rsx pattern is novel in this
# shell, so rows must be proven visible in UIA (label+value cell
# pairs claimed from one snapshot, geometrically on the same row)
# AND in the screenshots. If the tables do not render, this script
# records FAIL with dump+screenshot evidence (no app code is fixed
# here by design).
# Originals guarded: the guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; the path
# used is logged) must keep SHA-256 2BBF4BD6...04B before/after
# (asserted in-script, throw on mismatch), and its
# portable/settings.json must be unchanged. The copy's inputDirs
# is asserted to be exactly the one designated dir string before
# any launch; Downloads\aniota is never opened or scanned.
# Evidence (JSONL + screenshots + UIA dumps) -> task12-out/
# (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnWizard   = JP @(0x65B0,0x898F,0x30CF,0x30D6)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnStats    = JP @(0x7D71,0x8A08)
$BtnBackHome = JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)
$AriaHubName = JP @(0x30CF,0x30D6,0x540D)
$BtnSelect   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x9078,0x629E)
$BtnChange   = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x3092,0x5909,0x66F4)
$BtnCreate   = JP @(0x30CF,0x30D6,0x3092,0x4F5C,0x6210)
$LblGeneral  = JP @(0x4E00,0x822C)
$LblFolders  = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x6570)
$LblFiles    = JP @(0x30D5,0x30A1,0x30A4,0x30EB,0x6570)
$LblExtract  = JP @(0x62BD,0x51FA,0x8A2D,0x5B9A)
$LblPrevSize = JP @(0x30D7,0x30EC,0x30D3,0x30E5,0x30FC,0x753B,0x50CF,0x306E,0x30B5,0x30A4,0x30BA)
$LblThumbs   = JP @(0x30B5,0x30E0,0x30CD,0x30A4,0x30EB,0x306E,0x6570)
$LblClipSize = JP @(0x52D5,0x753B,0x30D7,0x30EC,0x30D3,0x30E5,0x30FC,0x306E,0x30B5,0x30A4,0x30BA)
$LblClipCnt  = JP @(0x52D5,0x753B,0x30D7,0x30EC,0x30D3,0x30E5,0x30FC,0x306E,0x6570)
$LblClipLen  = JP @(0x31,0x3064,0x306E,0x52D5,0x753B,0x30D7,0x30EC,0x30D3,0x30E5,0x30FC,0x306E,0x9577,0x3055)
$LblSrcPlace = JP @(0x52D5,0x753B,0x30D5,0x30A9,0x30EB,0x30C0,0x306E,0x5834,0x6240,0x3A)
$LblLengths  = JP @(0x52D5,0x753B,0x306E,0x9577,0x3055)
$LblSizes    = JP @(0x30D5,0x30A1,0x30A4,0x30EB,0x30B5,0x30A4,0x30BA)
$LblShortest = JP @(0x6700,0x77ED)
$LblLongest  = JP @(0x6700,0x9577)
$LblTotal    = JP @(0x5408,0x8A08)
$LblAverage  = JP @(0x5E73,0x5747)
$LblMin      = JP @(0x6700,0x5C0F)
$LblMax      = JP @(0x6700,0x5927)
$WatchMark   = JP @(0x20,0x28,0x76E3,0x8996,0x4E2D,0x29)
$FragPerVideo  = JP @(0x31,0x672C,0x3042,0x305F,0x308A)                            # "<n> per video" prefix
$FragEvery     = JP @(0x5206,0x3054,0x3068,0x306B,0x31,0x679A)                     # "one every <n> minutes" suffix
$FragNoExtract = JP @(0x62BD,0x51FA,0x3057,0x306A,0x3044)                          # "do not extract"
$FragSeconds   = JP @(0x79D2)                                                      # "seconds" unit
$NeedleGrid1 = 'rendering 0..1 of 1'
$NeedleGrid2 = 'rendering 0..2 of 2'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$KnownSettingsSha = '49386FF09EF8F3FBDDCF7485E6549182F7E240594CD4B5A9F80710A69977924F'
$ExactInput  = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$Hub2Name    = 'dioxus task12 hub'

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task12-out'
$SrcDir   = $ExactInput
$Copy1Dir = Join-Path $env:TEMP 'opencode\dioxus-task12-copy1'
$Hub2Out  = Join-Path $env:TEMP 'opencode\dioxus-task12-hub-out'
$Hub2Path = Join-Path $Hub2Out "$Hub2Name.vha2"
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task12-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task12-statistics-results.jsonl'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "source dir must never be aniota: $SrcDir" }
if ($SrcDir -ne $ExactInput) { throw "SrcDir is not the exact designated string: $SrcDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT12 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T12 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT12 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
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
    $r = New-Object RECT12
    if ($script:Hwnd -ne [IntPtr]::Zero) { [void][Win32T12]::GetWindowRect($script:Hwnd, [ref]$r) }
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
function Element-Center($el) {
    $r = $el.Current.BoundingRectangle
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = $r.Width; H = $r.Height }
}
function Ensure-Foreground {
    if ($script:Hwnd -ne [IntPtr]::Zero) {
        if ([System.Windows.Automation.AutomationElement]::FocusedElement.Current.NativeWindowHandle -ne $script:Hwnd.ToInt64()) {
            [void][Win32T12]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 200
        }
    }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T12]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    [void][Win32T12]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 150
    Mouse-Move $x $y
    [Win32T12]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T12]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Click-ElementCenter($el) {
    $c = Element-Center $el
    Mouse-Click $c.X $c.Y
    return "click=$($c.X),$($c.Y)"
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
    for ($i = 0; $i -lt 40 -and -not (Test-FolderDialogOpen); $i++) {
        Start-Sleep -Milliseconds 250
    }
    try {
        $dlgTitle2 = JP @(0x30D5,0x30A9,0x30EB,0x30C0,0x30FC,0x306E,0x9078,0x629E)
        $rootEl2 = [System.Windows.Automation.AutomationElement]::RootElement
        $cond2 = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, $dlgTitle2)
        $dlg2 = $rootEl2.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond2)
        if ($null -ne $dlg2) { [void][Win32T12]::SetForegroundWindow([IntPtr]$dlg2.Current.NativeWindowHandle) }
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
    $r = New-Object RECT12
    [void][Win32T12]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T12]::SetForegroundWindow($h)
    $ready = $false
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            $root = Get-Root
            $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
            $ready = ($names -contains $BtnStats) -and ($names -contains $BtnHome) -and ($names -contains $BtnWizard) -and ($names -contains $BtnSettings) -and ($names -contains $BtnPersons)
        } catch {}
    }
    if (-not $ready) { throw "header buttons (incl. Statistics nav) not ready" }
    # Visibility first (stored HWND + IsWindowVisible), only then
    # maximize: never ShowWindow before visibility is confirmed.
    $visibleAtMax = [Win32T12]::IsWindowVisible($h)
    if ($visibleAtMax) {
        [void][Win32T12]::ShowWindow($h, 3)
        Start-Sleep -Milliseconds 900
        [void][Win32T12]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
    }
    $wr = Get-WindowRectSafe
    $note += "launchMaximize visibleBefore=$visibleAtMax rect=$($wr.Left),$($wr.Top)-$($wr.Right),$($wr.Bottom)"
    return @{ Proc = $p; Hwnd = $h }
}
function Open-HubViaDialog($proc, [string]$path) {
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub button not invoked" }
    Start-Sleep -Milliseconds 1800
    $dlgs = @(Get-DialogWindows $proc.Id)
    if ($dlgs.Count -ge 1) {
        try { [void][Win32T12]::SetForegroundWindow([IntPtr]$dlgs[0].Current.NativeWindowHandle) } catch {}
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
    $script:note += "preparedCopy1=$Copy1Dir hub=$destHub inputDirs=$p0"
    return @{ HubPath = $destHub }
}
# ================= expected-value computation (same rules as statistics.rs) =================
function Round-HalfAway([double]$v) { return [Math]::Round($v, 0, [MidpointRounding]::AwayFromZero) }
function Format-LengthFolder([double]$secs) {
    if ([double]::IsNaN($secs)) { return '' }
    if ($secs -eq [double]::PositiveInfinity) { return 'every' }
    if ($secs -eq [double]::NegativeInfinity) { return '' }
    $d = [long][Math]::Floor($secs / 86400.0)
    $h = [long][Math]::Floor($secs / 3600.0)
    $m = ([long][Math]::Floor($secs / 60.0)) % 60
    if ($d -gt 3) { return "${d}+ days" }
    if ($h -gt 24) { return "${h} hr" }
    if ($h -ne 0) { return ('{0} hr {1:00} min' -f $h, $m) }
    if ($m -ne 0) { return "${m} min" }
    return '<1 min'
}
function Fixed1([long]$numerator, [long]$divisor) {
    $tenths = [long](($numerator * 10 + $divisor / 2) / $divisor)
    return ("{0}.{1}" -f [long]($tenths / 10), [long]($tenths % 10))
}
function Format-FileSizeMB([long]$bytes) {
    # rounded = Math.round(bytes/1048576) (half up for positives)
    $rounded = [long](Round-HalfAway ($bytes / 1048576.0))
    if ($rounded -gt 999000) { return "$(Fixed1 $rounded 1048576) TB" }
    if ($rounded -gt 999) { return "$(Fixed1 $rounded 1024) GB" }
    return "${rounded} MB"
}
function JsNum([double]$v) {
    if ([Math]::Abs($v) -le 9007199254740992.0 -and $v -eq [Math]::Floor($v)) { return ([long]$v).ToString() }
    return $v.ToString([System.Globalization.CultureInfo]::InvariantCulture)
}
function Is-Num($v) { return ($v -is [byte] -or $v -is [int] -or $v -is [long] -or $v -is [double] -or $v -is [decimal]) }
function Get-Expected($hub) {
    # folders: stored non-negative integer wins, else distinct
    # partialPath over non-deleted object entries (missing/non-string = "")
    $folders = $null
    $stored = $hub.numOfFolders
    if ((Is-Num $stored) -and ([double]$stored -ge 0) -and ([double]$stored -eq [Math]::Floor([double]$stored))) {
        $folders = [long]$stored
    }
    $count = 0
    $durMin = $null; $durMax = $null; $durTotal = 0.0
    $sizeMin = $null; $sizeMax = $null; $sizeTotal = [long]0
    $paths = @{}
    $images = @()
    if ($null -ne $hub.images) { $images = @($hub.images) }
    foreach ($im in $images) {
        if ($im -isnot [PSCustomObject]) { continue }
        if ($im.deleted -eq $true) { continue }
        $count += 1
        $dur = 0.0
        if (Is-Num $im.duration) { $dur = [double]$im.duration }
        $size = [long]0
        if (Is-Num $im.fileSize) { $size = [long][Math]::Truncate([double]$im.fileSize); if ($size -lt 0) { $size = 0 } }
        $durTotal += $dur
        $sizeTotal += $size
        if ($null -eq $durMin -or $dur -lt $durMin) { $durMin = $dur }
        if ($null -eq $durMax -or $dur -gt $durMax) { $durMax = $dur }
        if ($null -eq $sizeMin -or $size -lt $sizeMin) { $sizeMin = $size }
        if ($null -eq $sizeMax -or $size -gt $sizeMax) { $sizeMax = $size }
        $pp = ''
        if ($im.partialPath -is [string]) { $pp = $im.partialPath }
        $paths[$pp] = $true
    }
    if ($null -eq $folders) { $folders = [long]$paths.Count }
    $durAvg = 0.0; $sizeAvg = [long]0
    if ($count -gt 0) {
        $durAvg = Round-HalfAway ($durTotal / $count)
        $sizeAvg = [long](Round-HalfAway ($sizeTotal / $count))
    }
    # screenshot settings with defaults fill
    $ss = $hub.screenshotSettings
    $getNum = {
        param($key, $def)
        if ($null -ne $ss) {
            $prop = $ss.PSObject.Properties[$key]
            if ($null -ne $prop -and (Is-Num $prop.Value)) { return [double]$prop.Value }
        }
        return [double]$def
    }
    $height = & $getNum 'height' 288
    $fixed = $false
    if ($null -ne $ss -and $ss.fixed -is [bool]) { $fixed = [bool]$ss.fixed }
    $nPer = & $getNum 'n' 5
    $clipSnips = & $getNum 'clipSnippets' 0
    $clipH = & $getNum 'clipHeight' 144
    $clipLen = & $getNum 'clipSnippetLength' 1
    $thumbs = if ($fixed) { "$FragPerVideo $(JsNum $nPer)" } else { "$(JsNum $nPer) $FragEvery" }
    $clips = if ($clipSnips -gt 0) { "$FragPerVideo $(JsNum $clipSnips)" } else { $FragNoExtract }
    # rows in view order: label/value pairs
    $rows = @()
    $rows += ,@($LblFolders, "$folders")
    $rows += ,@($LblFiles, "$count")
    $rows += ,@($LblPrevSize, "$(JsNum $height)px")
    $rows += ,@($LblThumbs, $thumbs)
    if ($clipSnips -gt 0) { $rows += ,@($LblClipSize, "$(JsNum $clipH)px") }
    $rows += ,@($LblClipCnt, $clips)
    if ($clipSnips -gt 0) { $rows += ,@($LblClipLen, "$(JsNum $clipLen) $FragSeconds") }
    if ($count -eq 0) {
        $rows += ,@($LblShortest, '-'); $rows += ,@($LblLongest, '-')
        $rows += ,@($LblTotal, '-'); $rows += ,@($LblAverage, '-')
        $rows += ,@($LblMin, '-'); $rows += ,@($LblMax, '-')
        $rows += ,@($LblTotal, '-'); $rows += ,@($LblAverage, '-')
    } else {
        $rows += ,@($LblShortest, (Format-LengthFolder $durMin))
        $rows += ,@($LblLongest, (Format-LengthFolder $durMax))
        $rows += ,@($LblTotal, (Format-LengthFolder $durTotal))
        $rows += ,@($LblAverage, (Format-LengthFolder $durAvg))
        $rows += ,@($LblMin, (Format-FileSizeMB $sizeMin))
        $rows += ,@($LblMax, (Format-FileSizeMB $sizeMax))
        $rows += ,@($LblTotal, (Format-FileSizeMB $sizeTotal))
        $rows += ,@($LblAverage, (Format-FileSizeMB $sizeAvg))
    }
    return @{
        Count = $count; Folders = $folders
        DurMin = $durMin; DurMax = $durMax; DurTotal = $durTotal; DurAvg = $durAvg
        SizeMin = $sizeMin; SizeMax = $sizeMax; SizeTotal = $sizeTotal; SizeAvg = $sizeAvg
        ClipSnippets = $clipSnips; Fixed = $fixed
        Rows = $rows
    }
}
function Describe-Expected([string]$tag, $exp) {
    $parts = @()
    foreach ($r in $exp.Rows) { $parts += "[$($r[0])=$($r[1])]" }
    return "${tag}: count=$($exp.Count) folders=$($exp.Folders) dur(min=$($exp.DurMin) max=$($exp.DurMax) total=$($exp.DurTotal) avg=$($exp.DurAvg)) size(min=$($exp.SizeMin) max=$($exp.SizeMax) total=$($exp.SizeTotal) avg=$($exp.SizeAvg)) fixed=$($exp.Fixed) clipSnippets=$($exp.ClipSnippets) rows=$($parts -join ' ')"
}
# Assert statistics screen renders the expected rows: headings and
# source-folder path present; every expected label+value pair
# claimed from ONE UIA snapshot (distinct elements, value cell on
# the same row to the right of the label cell); clip rows hidden
# when clipSnippets=0. Returns $true iff all checks pass.
function Assert-StatsScreen([string]$tag, $exp, [string]$expectSrcPath, [bool]$expectWatch) {
    # UIA snapshots intermittently omit elements (task11 run 5/7
    # precedent): retry the whole snapshot a few times and accept
    # the first fully-matching one; every attempt's fails are
    # logged so a genuinely broken render still records FAIL.
    for ($snapTry = 1; $snapTry -le 4; $snapTry++) {
        $okTry = Assert-StatsScreenOnce $tag $exp $expectSrcPath $expectWatch $snapTry
        if ($okTry) { return $true }
        Start-Sleep -Milliseconds 1200
    }
    return $false
}
function Assert-StatsScreenOnce([string]$tag, $exp, [string]$expectSrcPath, [bool]$expectWatch, [int]$snapTry) {
    $fails = @()
    $all = @(Get-AllElements (Get-Root))
    # snapshot entries: name + center
    $snap = @()
    foreach ($el in $all) {
        try {
            $r = $el.Current.BoundingRectangle
            if ($r.Width -gt 0 -and $r.Height -gt 0 -and $el.Current.Name) {
                $snap += @{ Name = $el.Current.Name; X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2) }
            }
        } catch {}
    }
    $present = {}
    foreach ($h in @($LblGeneral, $LblExtract, $LblLengths, $LblSizes, $LblSrcPlace)) {
        $hit = @($snap | Where-Object { $_.Name -eq $h })
        if ($hit.Count -lt 1) { $fails += "heading-missing:[$h]" }
    }
    $srcHit = @($snap | Where-Object { $_.Name -eq $expectSrcPath })
    if ($srcHit.Count -lt 1) { $fails += "sourcePath-missing:[$expectSrcPath]" }
    $watchHit = @($snap | Where-Object { $_.Name -eq $WatchMark })
    if ($expectWatch -and $watchHit.Count -lt 1) { $fails += "watchMarker-missing" }
    if (-not $expectWatch -and $watchHit.Count -ge 1) { $fails += "watchMarker-unexpectedly-present" }
    if ($exp.ClipSnippets -le 0) {
        foreach ($hl in @($LblClipSize, $LblClipLen)) {
            $hit = @($snap | Where-Object { $_.Name -eq $hl })
            if ($hit.Count -ge 1) { $fails += "clipRow-should-be-hidden:[$hl]" }
        }
    }
    $claimed = @{}
    $rowIdx = 0
    foreach ($r in $exp.Rows) {
        $label = $r[0]; $value = $r[1]
        $bestL = -1; $bestV = -1; $bestDy = 1e9
        for ($i = 0; $i -lt $snap.Count; $i++) {
            if ($claimed.ContainsKey($i)) { continue }
            if ($snap[$i].Name -ne $label) { continue }
            for ($j = 0; $j -lt $snap.Count; $j++) {
                if ($claimed.ContainsKey($j) -or $j -eq $i) { continue }
                if ($snap[$j].Name -ne $value) { continue }
                if ($snap[$j].X -le $snap[$i].X) { continue }
                $dy = [Math]::Abs($snap[$j].Y - $snap[$i].Y)
                if ($dy -lt $bestDy) { $bestDy = $dy; $bestL = $i; $bestV = $j }
            }
            if ($bestDy -lt 40) { break }
        }
        if ($bestL -lt 0 -or $bestV -lt 0 -or $bestDy -ge 40) {
            $fails += "row${rowIdx}-unpaired label=[$label] value=[$value] bestDy=$bestDy"
        } else {
            $claimed[$bestL] = $true; $claimed[$bestV] = $true
        }
        $rowIdx += 1
    }
    $script:note += "${tag}StatsAssertTry$snapTry snapCount=$($snap.Count) fails=$($fails.Count) $($fails -join '|')"
    $script:AssertFails = @($fails)
    return ($fails.Count -eq 0)
}
function Get-ObservedRowValue([string]$label) {
    # Diagnostic: name of the nearest same-row Text element to the
    # right of the leftmost exact-label Text element.
    $snap = @()
    foreach ($el in (Get-AllElements (Get-Root))) {
        try {
            $r = $el.Current.BoundingRectangle
            if ($r.Width -gt 0 -and $r.Height -gt 0 -and $el.Current.Name -and $el.Current.ControlType.ProgrammaticName -eq 'ControlType.Text') {
                $snap += @{ Name = $el.Current.Name; X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2) }
            }
        } catch {}
    }
    $labIdx = -1; $labX = 1e9; $labY = 0
    for ($i = 0; $i -lt $snap.Count; $i++) {
        if ($snap[$i].Name -eq $label -and $snap[$i].X -lt $labX) { $labIdx = $i; $labX = $snap[$i].X; $labY = $snap[$i].Y }
    }
    if ($labIdx -lt 0) { return 'label-not-found' }
    $best = $null; $bestX = 1e9
    for ($i = 0; $i -lt $snap.Count; $i++) {
        if ($i -eq $labIdx) { continue }
        if ($snap[$i].X -gt $labX -and [Math]::Abs($snap[$i].Y - $labY) -lt 25 -and $snap[$i].X -lt $bestX) {
            $bestX = $snap[$i].X; $best = $snap[$i].Name
        }
    }
    if ($null -eq $best) { return 'no-value-same-row' }
    return "$best"
}
function Goto-Statistics {
    for ($attempt = 1; $attempt -le 3; $attempt++) {
        $root = Get-Root
        if (-not (Invoke-ButtonByName $root $BtnStats)) { continue }
        $h = Wait-Text (Get-Root) $LblGeneral 15
        if ($null -ne $h) { return "attempt$attempt heading=[$h]" }
        $script:note += "gotoStats try$attempt invoked but General heading not seen"
        Start-Sleep -Milliseconds 800
    }
    return $null
}

$pass = $false
$corePass = $false
$vcSettingsShaBefore = $null
$renderGate = 'FAIL-DEAD'
$distinctGate = 'FAIL-DEAD'
$foldersWizardGate = 'FAIL-DEAD'
$foldersReopenGate = 'FAIL-DEAD'
$script:AssertFails = @()
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe (rebuild first)" }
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
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF...04B value BEFORE journey (asserted)" }
    if ($vcSettingsShaBefore -ne $KnownSettingsSha) { $note += "WARNING settings SHA differs from known 4938...924F value before journey (guard compares before/after regardless)" }

    # Fresh portable settings COPY (app never touches the original).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash)"

    $prep1 = Prepare-Copy1
    $hub1 = $prep1.HubPath
    $hub1Json = (Read-JsonRetry $hub1 10).Json
    if ($null -eq $hub1Json) { throw "copy1 .vha2 not readable after prepare" }
    $exp1 = Get-Expected $hub1Json
    $note += (Describe-Expected 'exp1' $exp1)
    $note += "copy1HubName=$($hub1Json.hubName)"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ================= Launch 1: fixture copy 1 statistics =================
    $l1 = Launch-App; $proc = $l1.Proc; $script:CurProc = $proc
    $note += "launch1 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task12-00-launch1.png')

    $dlgCount = Open-HubViaDialog $proc $hub1
    $grid = Wait-Text (Get-Root) $NeedleGrid1 20
    $note += "openCopy1Dialogs=$dlgCount grid=[$grid]"
    if ($null -eq $grid) { throw "grid 'rendering 0..1 of 1' not found after opening copy1" }
    [void][Win32T12]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 1200
    Log-Step 'open-copy1' 'PASS' "grid=[$grid] dialogs=$dlgCount"

    $goto1 = Goto-Statistics
    $note += "gotoStats1=$goto1"
    if ($null -eq $goto1) {
        $null = Dump-UIA 'no-stats-heading-copy1'
        try { Save-FullScreenshot (Shot 'task12-01-copy1-stats-NOHEADING.png') } catch {}
        Log-Gate 'render-tables' 'FAIL-DEAD' "Statistics heading [$LblGeneral] never appeared after nav (copy1)"
        throw "Statistics screen heading never appeared (copy1)"
    }
    Start-Sleep -Milliseconds 1200
    $null = Dump-UIA 'copy1-statistics'
    try { Save-FullScreenshot (Shot 'task12-01-copy1-statistics.png') } catch {}
    $render1 = Assert-StatsScreen 'copy1' $exp1 $ExactInput $false
    Log-Gate 'render-tables' $(if ($render1) { 'PASS' } else { 'FAIL' }) "copy1 rows paired in UIA=$render1 (see notes for fails; screenshot task12-01-copy1-statistics.png)"
    if ($render1) { $renderGate = 'PASS' }
    if (-not $render1) {
        throw "copy1 Statistics rows did not match script-computed expectations pairwise in UIA"
    }
    Log-Step 'copy1-statistics' 'PASS' "all expected rows paired (folders/files/extraction/length/size); clip rows hidden as computed"

    [void](Clean-Close 'launch1')
    $proc = $null
    $hub1After = (Read-JsonRetry $hub1 10).Json
    $exp1After = Get-Expected $hub1After
    $note += (Describe-Expected 'exp1AfterClose' $exp1After)
    if (($exp1After.Count -ne $exp1.Count) -or ("$($exp1After.Rows | ForEach-Object { $_[1] })" -ne "$($exp1.Rows | ForEach-Object { $_[1] })")) {
        $note += "WARNING copy1 stats expectations changed after close (app save rewrote the copy; original unaffected)"
    }
    Log-Step 'launch1-close-disk' 'PASS' "clean X exit; copy re-read ok"

    # ================= Launch 2: wizard 2-item hub =================
    if (Test-Path $Hub2Out) { Remove-Item $Hub2Out -Recurse -Force }
    New-Item -ItemType Directory -Path $Hub2Out | Out-Null
    $note += "hub2OutCleaned=$Hub2Out"
    $l2 = Launch-App; $proc = $l2.Proc; $script:CurProc = $proc
    $note += "launch2 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task12-02-launch2.png')
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnWizard)) { throw "new-hub button not invoked" }
    Start-Sleep -Milliseconds 1200
    $root = Get-Root
    $setHow = Set-EditValue $root $AriaHubName $Hub2Name
    $note += "hub2NameSet=$setHow value=$Hub2Name"
    Start-Sleep -Milliseconds 600
    $root = Get-Root
    $selectButtons = @(Find-ButtonsByName $root $BtnSelect)
    if ($selectButtons.Count -lt 1) { throw "source folder button not found" }
    $sorted = @($selectButtons | Sort-Object { $_.Current.BoundingRectangle.Y })
    $sorted[0].GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 1800
    $pick1 = Pick-FolderViaDialog $SrcDir
    $note += "hub2SourcePick=$pick1"
    Start-Sleep -Milliseconds 1500
    $srcText = Wait-Text (Get-Root) $SrcDir 10
    $note += "hub2SourcePathShown=[$srcText]"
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
    $pick2 = Pick-FolderViaDialog $Hub2Out
    $note += "hub2OutputPick=$pick2"
    Start-Sleep -Milliseconds 1500
    $outText = Test-TextPresent (Get-Root) $Hub2Out
    $note += "hub2OutputPathShown=[$outText]"
    if ($null -eq $outText) { throw "output path not shown after folder pick" }
    $root = Get-Root
    $createEnabled = Test-ButtonEnabled $root $BtnCreate
    $note += "hub2CreateEnabledAfterFill=$createEnabled"
    if (-not $createEnabled) { throw "Create button not enabled after fill" }
    [void][Win32T12]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    try { Save-FullScreenshot (Shot 'task12-03-hub2-wizard-filled.png') } catch {}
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
    [void][Win32T12]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 1200
    try { Save-FullScreenshot (Shot 'task12-04-hub2-grid2.png') } catch {}
    Log-Step 'wizard-hub2' 'PASS' "grid=[$gridHub2] thumbs=2"

    # Expectations computed from the hub2 .vha2 ON DISK now.
    $hub2Read = Read-JsonRetry $Hub2Path 20
    if ($null -eq $hub2Read.Json) { throw "hub2 .vha2 not readable on disk after import: $($hub2Read.Err)" }
    $hub2Json = $hub2Read.Json
    $exp2 = Get-Expected $hub2Json
    $note += (Describe-Expected 'exp2' $exp2)
    if ($exp2.Count -ne 2) { throw "hub2 disk images counted != 2 (count=$($exp2.Count))" }
    # Distinctness gates (raw computed stats; formatted also reported).
    $lenVals = @((Format-LengthFolder $exp2.DurMin), (Format-LengthFolder $exp2.DurMax), (Format-LengthFolder $exp2.DurTotal), (Format-LengthFolder $exp2.DurAvg))
    $sizeVals = @((Format-FileSizeMB $exp2.SizeMin), (Format-FileSizeMB $exp2.SizeMax), (Format-FileSizeMB $exp2.SizeTotal), (Format-FileSizeMB $exp2.SizeAvg))
    $rawDistinct = ($exp2.DurMin -ne $exp2.DurMax) -and ($exp2.SizeMin -ne $exp2.SizeMax) -and ($exp2.DurTotal -ne $exp2.DurMax) -and ($exp2.SizeTotal -ne $exp2.SizeMax)
    $distinctGate = if ($rawDistinct) { 'PASS' } else { 'FAIL' }
    Log-Gate 'hub2-distinct-raw' $distinctGate "dur min=$($exp2.DurMin) max=$($exp2.DurMax) total=$($exp2.DurTotal) avg=$($exp2.DurAvg); size min=$($exp2.SizeMin) max=$($exp2.SizeMax) total=$($exp2.SizeTotal) avg=$($exp2.SizeAvg); formattedLen=$($lenVals -join '|') formattedSize=$($sizeVals -join '|')"

    $goto2 = Goto-Statistics
    $note += "gotoStats2=$goto2"
    if ($null -eq $goto2) {
        $null = Dump-UIA 'no-stats-heading-hub2'
        try { Save-FullScreenshot (Shot 'task12-05-hub2-stats-NOHEADING.png') } catch {}
        Log-Gate 'render-tables' 'FAIL-DEAD' "Statistics heading never appeared (hub2)"
        throw "Statistics screen heading never appeared (hub2)"
    }
    Start-Sleep -Milliseconds 1200
    $null = Dump-UIA 'hub2-statistics'
    try { Save-FullScreenshot (Shot 'task12-05-hub2-statistics.png') } catch {}
    # hub2 source folder row: from disk inputDirs (first sorted key's path; watch flag)
    $hub2Watch = $false; $hub2Src = $SrcDir
    try {
        $props = @($hub2Json.inputDirs.PSObject.Properties | Sort-Object { [int]$_.Name })
        if ($props.Count -ge 1) {
            if ($props[0].Value.path -is [string]) { $hub2Src = $props[0].Value.path }
            if ($props[0].Value.watch -eq $true) { $hub2Watch = $true }
        }
    } catch {}
    $render2 = Assert-StatsScreen 'hub2' $exp2 $hub2Src $hub2Watch
    $hub2Fails = @($script:AssertFails)
    $observedFolders2 = Get-ObservedRowValue $LblFolders
    $note += "hub2ObservedFoldersValue=[$observedFolders2] diskExpected=[$($exp2.Folders)] fails=$($hub2Fails -join '|')"
    $foldersOnlyFail = ($hub2Fails.Count -eq 1) -and ("$($hub2Fails[0])" -like 'row0-unpaired*')
    if ($foldersOnlyFail) {
        # Recorded defect, NOT fixed here: after wizard creation the
        # shell's in-memory hub carries the template numOfFolders=0
        # (crates/vha-core/src/handlers.rs wizard final_object)
        # while the on-disk save recomputes it to 1
        # (hub::prepare_for_save); statistics.rs prefers the stored
        # field, so the screen shows 0 against disk truth 1. All
        # other rows paired. The reopen leg below characterizes it.
        $foldersWizardGate = 'FAIL'
        Log-Gate 'hub2-folders-after-wizard' 'FAIL' "diskFolders=$($exp2.Folders) observed=[$observedFolders2] (sole failing row; screenshot task12-05-hub2-statistics.png)"
        Log-Gate 'render-tables-hub2' 'PASS' "all non-folders rows paired in UIA (folders row recorded separately above)"
        $render2 = $true
    } elseif ($render2) {
        $foldersWizardGate = 'PASS'
        Log-Gate 'hub2-folders-after-wizard' 'PASS' "diskFolders=$($exp2.Folders) observed=[$observedFolders2]"
        Log-Gate 'render-tables-hub2' 'PASS' "hub2 rows paired in UIA screenshot=task12-05-hub2-statistics.png"
    } else {
        Log-Gate 'render-tables-hub2' 'FAIL' "hub2 rows paired in UIA=$render2 fails=$($hub2Fails -join '|') screenshot=task12-05-hub2-statistics.png"
        throw "hub2 Statistics rows did not match script-computed expectations pairwise in UIA"
    }
    Log-Step 'hub2-statistics' 'PASS' "expected rows paired vs disk-computed min/max/total/average (folders-row defect gated separately)"
    if ($renderGate -ne 'PASS') { $renderGate = 'PASS' }

    [void](Clean-Close 'launch2')
    $proc = $null
    $hub2After = (Read-JsonRetry $Hub2Path 15).Json
    $exp2After = Get-Expected $hub2After
    $note += (Describe-Expected 'exp2AfterClose' $exp2After)
    Log-Step 'launch2-close-disk' 'PASS' "clean X exit; hub2 re-read ok"

    # ================= Launch 3: reopen hub2, Statistics again =================
    # Characterization leg for the after-wizard folders defect: the
    # hub is now loaded from disk, where numOfFolders was recomputed
    # on save, so the folders row should show the disk value here.
    $l3 = Launch-App; $proc = $l3.Proc; $script:CurProc = $proc
    $note += "launch3 hwnd=$($script:Hwnd) pid=$($proc.Id)"
    $dlgCount3 = Open-HubViaDialog $proc $Hub2Path
    $grid3 = Wait-Text (Get-Root) $NeedleGrid2 20
    $note += "reopenHub2Dialogs=$dlgCount3 grid=[$grid3]"
    if ($null -eq $grid3) { throw "grid 0..2 not found after reopening hub2" }
    [void][Win32T12]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 1000
    $goto3 = Goto-Statistics
    $note += "gotoStats3=$goto3"
    if ($null -eq $goto3) {
        $null = Dump-UIA 'no-stats-heading-hub2-reopen'
        try { Save-FullScreenshot (Shot 'task12-06-hub2-reopen-NOHEADING.png') } catch {}
        throw "Statistics screen heading never appeared (hub2 reopen)"
    }
    Start-Sleep -Milliseconds 1200
    $null = Dump-UIA 'hub2-reopen-statistics'
    try { Save-FullScreenshot (Shot 'task12-06-hub2-reopen-statistics.png') } catch {}
    $hub2ReRead = (Read-JsonRetry $Hub2Path 15).Json
    $exp2r = Get-Expected $hub2ReRead
    $note += (Describe-Expected 'exp2Reopen' $exp2r)
    $render3 = Assert-StatsScreen 'hub2reopen' $exp2r $hub2Src $hub2Watch
    $observedFolders3 = Get-ObservedRowValue $LblFolders
    $note += "hub2ReopenObservedFoldersValue=[$observedFolders3] diskExpected=[$($exp2r.Folders)] paired=$render3 fails=$(@($script:AssertFails) -join '|')"
    if ($render3) {
        $foldersReopenGate = 'PASS'
        Log-Gate 'hub2-folders-after-reopen' 'PASS' "diskFolders=$($exp2r.Folders) observed=[$observedFolders3] all rows paired after reopen (screenshot task12-06-hub2-reopen-statistics.png)"
        Log-Step 'hub2-reopen-statistics' 'PASS' "all rows paired incl. folders vs disk expectations after reopen"
    } else {
        $foldersReopenGate = 'FAIL'
        Log-Gate 'hub2-folders-after-reopen' 'FAIL' "diskFolders=$($exp2r.Folders) observed=[$observedFolders3] paired=$render3 fails=$(@($script:AssertFails) -join '|') screenshot=task12-06-hub2-reopen-statistics.png"
        [void](Clean-Close 'launch3')
        $proc = $null
        throw "hub2 reopen Statistics rows did not match disk expectations"
    }
    [void](Clean-Close 'launch3')
    $proc = $null
    Log-Step 'launch3-close-disk' 'PASS' "clean X exit after reopen leg"

    $corePass = $true
    $pass = $true
} catch {
    try {
        if ($script:Hwnd -ne [IntPtr]::Zero) { Save-FullScreenshot (Shot 'task12-99-failure.png') }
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
    journey = 'task12-statistics'
    pass = $pass
    corePass = $corePass
    renderGate = $renderGate
    distinctGate = $distinctGate
    foldersAfterWizardGate = $foldersWizardGate
    foldersAfterReopenGate = $foldersReopenGate
    gates = ($gateResults -join '; ')
    guardOk = $guardOk
    notes = ($note -join '; ')
}
$line = $entry | ConvertTo-Json -Compress
Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
Write-Output $line
Write-Output "SUMMARY pass=$pass corePass=$corePass guardOk=$guardOk renderGate=$renderGate distinctGate=$distinctGate foldersWizard=$foldersWizardGate foldersReopen=$foldersReopenGate"
Write-Output "GATES:"
foreach ($g in $gateResults) { Write-Output "  $g" }
if ($pass) { exit 0 } else { exit 1 }
