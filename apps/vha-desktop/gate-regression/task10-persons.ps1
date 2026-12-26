# Task 10 (Phase 3 slice 2): GUI verification of the persons/face UI
# on a throwaway COPY of the visual-check2 fixture.
#
# Journey (core): open fixture copy (inputDirs rewritten in the COPY
# ONLY to the one designated spike-videos dir; faceSettings.modelPack
# aligned to the copy index modelId via the pack->modelId mapping in
# crates/vha-core/src/face.rs pack_info: buffalo_l-r50 = quality,
# buffalo_sc-mbf = light, lvface-t-glint360k = lvface) -> sidebar 2
# persons with crops -> sidebar filter narrows grid -> toolbar clear
# chip clears -> Persons screen 2 cards -> rename p000001 (persisted)
# -> hide+unhide p000001 (persisted) -> detected-faces viewer
# (p000001 10 faces + p000004 11 faces = 21) -> pin representative via
# plain click (persisted) -> bulk exclude 2 faces via Ctrl-add
# (pin leaves Selected: 1, so Ctrl-click expects Selected: 2),
# disk-verified, then bulk restore (persisted both)
# both) -> split one p000004 group to a new person (proper subset) ->
# move a group to unassigned, then back to p000004 (persisted) ->
# Settings: face enabled toggled (copy .vha2 persisted while running),
# showPersonsSidebar off->on (settings COPY persisted) -> with a
# person filter active, hub-switch to a SECOND fresh copy: no stale
# persons/filter (sidebar shows copy-2 persons only, renamed name
# absent, clear chip absent) -> clean X exit.
# TASK4 runtime gates (recorded honestly, non-fatal to the core pass
# when the checkbox fallback works): Ctrl+click and Win(Meta)+click
# on a card toggle merge selection instead of navigating; merge via
# header-toggle checkboxes incl. a double-toggle check; payload-
# change arm reset (arm merge, hide a person -> index refresh ->
# arm+selection cleared, no merge executed); screen Esc -> Home.
# The final destructive merge (split-off person into p000001) runs
# LAST among the Persons-screen edits, via the checkbox path.
# Optional labeled step (only after the core journey PASSes):
# select the light pack in Settings, download it through the UI
# (user-authorized; writes the real %APPDATA%\Video Hub App 3\
# face-models), then Scan now on a SEPARATE fresh fixture copy whose
# faces/ folder was removed from the COPY (fresh-scan setup, so the
# light pack does not model-mismatch an existing buffalo index).
# Network/download/scan failure there is recorded as step-failed;
# the core journey still PASSes.
# Originals guarded: the guarded hub (Downloads\visual-check2 when
# present, else the %TEMP%\opencode\visual-check2 copy; the path used
# is logged) must keep SHA-256 2BBF4BD6...04B before/after, and its
# portable/settings.json must be unchanged (the app runs against a
# fresh temp settings COPY via PORTABLE_EXECUTABLE_DIR). The copy's
# inputDirs is asserted to be exactly the one designated dir string
# before any launch; Downloads\aniota is never opened or scanned.
# Evidence (JSONL + screenshots + UIA dumps) -> task10-out/ (uncommitted).
$ErrorActionPreference = 'Continue'

function JP([int[]]$codes) { return -join ($codes | ForEach-Object { [char]$_ }) }

$BtnHome     = JP @(0x30CF,0x30D6,0x3092,0x958B,0x304F)
$BtnSettings = JP @(0x8A2D,0x5B9A)
$BtnPersons  = JP @(0x4EBA,0x7269)
$BtnViewAll  = JP @(0x3059,0x3079,0x3066,0x8868,0x793A)
$ChipPrefix  = JP @(0x4EBA,0x7269,0x30D5,0x30A3,0x30EB,0x30BF,0x30FC,0x3092,0x30AF,0x30EA,0x30A2)
# Persons screen copy (Task 2, all Japanese). The script stays ASCII:
# every term is encoded as JP @(0x...). Keep these in sync with
# apps/vha-desktop/src/persons.rs.
$BackHome        = JP @(0x30DB,0x30FC,0x30E0,0x306B,0x623B,0x308B)                                       # Home -> back
$VideosWord      = JP @(0x52D5,0x753B)                                                                    # videos
$FacesWord       = JP @(0x9854)                                                                           # faces
$CountWord       = JP @(0x500B)                                                                           # counter unit
$DetectedFaces   = JP @(0x691C,0x51FA,0x3057,0x305F,0x9854)                                               # detected faces
$GroupsWord      = JP @(0x30B0,0x30EB,0x30FC,0x30D7)                                                      # groups
$HideWord        = JP @(0x975E,0x8868,0x793A)                                                             # hide
$UnhideWord      = JP @(0x975E,0x8868,0x793A,0x3092,0x89E3,0x9664)                                          # unhide (clear hidden)
$MoveWord        = JP @(0x79FB,0x52D5)                                                                    # move
$MoveConfirm     = JP @(0x79FB,0x52D5,0x3092,0x78BA,0x5B9A)                                                # confirm move
$SplitWord       = JP @(0x5206,0x5272)                                                                    # split
$UnassignedWord  = JP @(0x672A,0x5272,0x308A,0x5F53,0x3066)                                               # unassigned
$NewPersonSplit  = JP @(0x65B0,0x3057,0x3044,0x4EBA,0x7269,0xFF08,0x5206,0x5272,0xFF09)                   # new person (split)
$MoveGroupsTo    = JP @(0x30B0,0x30EB,0x30FC,0x30D7,0x306E,0x79FB,0x52D5,0x5148)                           # move groups to
$MoveUnassignedTo = JP @(0x672A,0x5272,0x308A,0x5F53,0x3066,0x30B0,0x30EB,0x30FC,0x30D7,0x306E,0x79FB,0x52D5,0x5148) # move unassigned groups to
$SelectAtLeast2  = JP @(0x7D71,0x5408,0x3059,0x308B,0x4EBA,0x7269,0x3092,0x32,0x4EBA,0x4EE5,0x4E0A,0x9078,0x629E) # select at least 2 people
$MergeWord       = JP @(0x7D71,0x5408)                                                                   # merge
$MergePeople     = JP @(0x4EBA,0x7269,0x3092,0x7D71,0x5408)                                               # merge people
$ConfirmMerge    = JP @(0x7D71,0x5408,0x3092,0x78BA,0x5B9A)                                               # confirm merge
$CancelWord      = JP @(0x30AD,0x30E3,0x30F3,0x30BB,0x30EB)                                               # cancel
$SelectedWord    = JP @(0x9078,0x629E,0x4E2D)                                                            # selected
$RestoreWord     = JP @(0x5FA9,0x5143)                                                                    # restore
$MarkFalseWord   = JP @(0x8AA4,0x691C,0x51FA,0x3068,0x3057,0x3066,0x9664,0x5916)                          # mark false detection
$FalseDetWord    = JP @(0x8AA4,0x691C,0x51FA)                                                             # false detection
$CloseDetected   = JP @(0x691C,0x51FA,0x3057,0x305F,0x9854,0x3092,0x9589,0x3058,0x308B)                   # close detected faces
$NeedleGrid1 = 'rendering 0..1 of 1'
$NeedleGrid0 = 'rendering 0..0 of 0'
$KnownHubSha = '2BBF4BD65D0737C9E3C85B3D4F9F242205C46EB701A72593508431D4CA5AB04B'
$ExactInput  = 'C:\Users\match\AppData\Local\Temp\opencode\dioxus-spike-videos'
$RenamedName = 'Task10 Renamed'
# pack_info() mapping in crates/vha-core/src/face.rs (lines 21-39):
# modelId -> pack. buffalo_l-r50 is the default arm ("quality").
$PackByModelId = @{
    'buffalo_l-r50'      = 'quality'
    'buffalo_sc-mbf'     = 'light'
    'lvface-t-glint360k' = 'lvface'
}

$AppDir   = Split-Path $PSScriptRoot -Parent
$Exe      = Join-Path $AppDir 'target\debug\vha-desktop.exe'
$OutDir   = Join-Path $PSScriptRoot 'task10-out'
$SrcDir   = $ExactInput
$Copy1Dir    = Join-Path $env:TEMP 'opencode\dioxus-task10-copy1'
$Copy2Dir    = Join-Path $env:TEMP 'opencode\dioxus-task10-copy2'
$ScanCopyDir = Join-Path $env:TEMP 'opencode\dioxus-task10-scan-copy'
$DownloadsVcHub = 'C:\Users\match\Downloads\visual-check2\gerrardon.vha2'
$TempVcHub      = Join-Path $env:TEMP 'opencode\visual-check2\gerrardon.vha2'
$VcHub          = if (Test-Path $DownloadsVcHub) { $DownloadsVcHub } else { $TempVcHub }
$VcDir          = Split-Path $VcHub -Parent
$VcSettings     = Join-Path $VcDir 'portable\settings.json'
if (-not (Test-Path $VcSettings)) {
    $VcSettings = Join-Path $env:TEMP 'opencode\visual-check2\portable\settings.json'
}
$Portable     = Join-Path $env:TEMP 'opencode\dioxus-task10-portable'
$TestSettings = Join-Path $Portable 'settings.json'
$WindowTitle  = 'Video Hub App 3'
$ResultsJsonl = Join-Path $OutDir 'task10-persons-results.jsonl'
$ModelsRoot   = Join-Path $env:APPDATA 'Video Hub App 3\face-models'

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
if ($SrcDir -match 'aniota') { throw "source dir must never be aniota: $SrcDir" }
if ($SrcDir -ne $ExactInput) { throw "SrcDir is not the exact designated string: $SrcDir" }

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Drawing, System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct RECT10 { public int Left; public int Top; public int Right; public int Bottom; }
public static class Win32T10 {
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT10 rect);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern void keybd_event(byte bVk, byte bScan, uint dwFlags, UIntPtr dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
}
"@

$script:Hwnd = [IntPtr]::Zero
$note = @()
$stepLog = @()

function Log-Step([string]$name, [string]$result, [string]$detail) {
    $line = "step=$name result=$result $detail"
    $script:stepLog += $line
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
            $lines += "$ct | name=[$n] | rect=($([int]$r.X),$([int]$r.Y),$([int]$r.Width),$([int]$r.Height)) enabled=$($el.Current.IsEnabled)"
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
function Find-TextsContaining($root, [string]$needle) {
    $out = @()
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.Name -and $el.Current.Name.Contains($needle)) {
                $r = $el.Current.BoundingRectangle
                if ($r.Width -gt 0 -and $r.Height -gt 0) { $out += $el }
            }
        } catch {}
    }
    return $out
}
function Find-PersonsTitle($root) {
    # The Persons screen title (span.title-lg) carries the same name as
    # the header nav button and any sidebar entry, so a plain exact-name
    # search is ambiguous. Anchor on the back-to-home button, which sits
    # right next to the title in the main content area, and return the
    # nearest element whose name equals the persons nav label.
    $anchor = $null
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.Name -eq $BackHome) { $anchor = $el; break }
        } catch {}
    }
    if ($null -eq $anchor) { return @() }
    $a = $anchor.Current.BoundingRectangle
    $ax = $a.X + $a.Width / 2; $ay = $a.Y + $a.Height / 2
    $best = $null; $bestD = [double]::MaxValue
    foreach ($el in (Get-AllElements $root)) {
        try {
            if ($el.Current.Name -ne $BtnPersons) { continue }
            $r = $el.Current.BoundingRectangle
            $d = [Math]::Sqrt([Math]::Pow(($r.X + $r.Width / 2) - $ax, 2) + [Math]::Pow(($r.Y + $r.Height / 2) - $ay, 2))
            if ($d -lt $bestD) { $bestD = $d; $best = $el }
        } catch {}
    }
    if ($null -eq $best) { return @() }
    return @($best)
}
function Element-Center($el) {
    $r = $el.Current.BoundingRectangle
    return @{ X = [int]($r.X + $r.Width / 2); Y = [int]($r.Y + $r.Height / 2); W = $r.Width; H = $r.Height }
}
function Mouse-Move([int]$x, [int]$y) {
    [void][Win32T10]::SetCursorPos($x, $y)
    Start-Sleep -Milliseconds 120
}
function Mouse-Click([int]$x, [int]$y) {
    Mouse-Move $x $y
    [Win32T10]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T10]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
}
function Key-Down([byte]$vk) { [Win32T10]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Key-Up([byte]$vk) { [Win32T10]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Click-ElementCenter($el) {
    $c = Element-Center $el
    Mouse-Click $c.X $c.Y
    return "click=$($c.X),$($c.Y)"
}
function Click-ElementWithVk($el, [byte]$vk) {
    $c = Element-Center $el
    Mouse-Move $c.X $c.Y
    Key-Down $vk
    Start-Sleep -Milliseconds 180
    [Win32T10]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 90
    [Win32T10]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 120
    Key-Up $vk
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
function Find-ButtonNearText($root, [string]$anchorText, [string]$buttonName) {
    # Retry briefly: right after a disk-side persist the UI payload
    # refresh lags a beat and the anchor/card may be mid-rerender.
    $deadline = (Get-Date).AddSeconds(10)
    while ($true) {
        $r = Get-Root
        if ($null -eq $r) { $r = $root }
        $anchors = @(Find-TextsExact $r $anchorText)
        if ($anchors.Count -eq 0) { $anchors = @(Find-TextsContaining $r $anchorText) }
        if ($anchors.Count -gt 0) {
            $a = Element-Center $anchors[0]
            $best = $null; $bestD = [double]::MaxValue
            foreach ($b in (Find-ButtonsByName $r $buttonName)) {
                try {
                    $c = Element-Center $b
                    $d = [Math]::Sqrt([Math]::Pow($c.X - $a.X, 2) + [Math]::Pow($c.Y - $a.Y, 2))
                    if ($d -lt $bestD) { $bestD = $d; $best = $b }
                } catch {}
            }
            if ($null -ne $best) { return $best }
        }
        if ((Get-Date) -ge $deadline) { return $null }
        Start-Sleep -Milliseconds 400
    }
}
function Get-CheckBoxNearAnchor([string]$anchorLabel) {
    $r = Get-Root
    $anchors = @(Find-TextsExact $r $anchorLabel)
    if ($anchors.Count -eq 0) { $anchors = @(Find-TextsContaining $r $anchorLabel) }
    if ($anchors.Count -eq 0) { return $null }
    $a = Element-Center $anchors[0]
    $best = $null; $bestD = [double]::MaxValue
    foreach ($cb in @(Get-CheckBoxes $r)) {
        try {
            $c = Element-Center $cb
            $d = [Math]::Sqrt([Math]::Pow($c.X - $a.X, 2) + [Math]::Pow($c.Y - $a.Y, 2))
            if ($d -lt $bestD) { $bestD = $d; $best = $cb }
        } catch {}
    }
    return $best
}
function Get-CardImageNearAnchor([string]$anchorLabel) {
    # The card crop <img> (click bubbles to the card handler; the name
    # div stops propagation for rename and must NOT be the target).
    $r = Get-Root
    $anchors = @(Find-TextsExact $r $anchorLabel)
    if ($anchors.Count -eq 0) { $anchors = @(Find-TextsContaining $r $anchorLabel) }
    if ($anchors.Count -eq 0) { return $null }
    $a = Element-Center $anchors[0]
    $best = $null; $bestD = [double]::MaxValue
    foreach ($img in @(Get-ElementsByType $r 'ControlType.Image')) {
        try {
            $rect = $img.Current.BoundingRectangle
            if ($rect.Width -lt 100 -or $rect.Height -lt 60) { continue }
            $c = Element-Center $img
            $d = [Math]::Sqrt([Math]::Pow($c.X - $a.X, 2) + [Math]::Pow($c.Y - $a.Y, 2))
            if ($d -lt $bestD) { $bestD = $d; $best = $img }
        } catch {}
    }
    return $best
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
function Find-CheckBoxByAria($root, [string]$aria) {
    foreach ($cb in (Get-CheckBoxes $root)) {
        try { if ($cb.Current.Name -eq $aria -or $cb.Current.Name.Contains($aria)) { return $cb } } catch {}
    }
    return $null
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
function Click-CloseX([IntPtr]$hwnd) {
    $r = New-Object RECT10
    [void][Win32T10]::GetWindowRect($hwnd, [ref]$r)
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
    [void][Win32T10]::SetForegroundWindow($h)
    $ready = $false
    for ($i = 0; $i -lt 120 -and -not $ready; $i++) {
        Start-Sleep -Milliseconds 500
        try {
            $root = Get-Root
            $names = @(); foreach ($b in (Get-Buttons $root)) { $names += $b.Current.Name }
            $ready = ($names -contains $BtnHome) -and ($names -contains $BtnSettings) -and ($names -contains $BtnPersons)
        } catch {}
    }
    if (-not $ready) { throw "header buttons not ready" }
    return @{ Proc = $p; Hwnd = $h }
}
function Open-HubViaDialog($proc, [string]$path) {
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnHome)) { throw "open-hub button not invoked" }
    Start-Sleep -Milliseconds 1800
    $dlgs = @(Get-DialogWindows $proc.Id)
    if ($dlgs.Count -ge 1) {
        try { [void][Win32T10]::SetForegroundWindow([IntPtr]$dlgs[0].Current.NativeWindowHandle) } catch {}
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
# ---- disk helpers (always re-read the COPY from disk) ----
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
function Copy-IndexPath([string]$copyDir, [string]$hubFileName) {
    $hubName = [System.IO.Path]::GetFileNameWithoutExtension($hubFileName)
    return (Join-Path $copyDir ("vha-" + $hubName + "\faces\index.json"))
}
function Read-CopyIndex([string]$copyDir, [string]$hubFileName, [int]$retrySec = 10) {
    return Read-JsonRetry (Copy-IndexPath $copyDir $hubFileName) $retrySec
}
function Get-PersonRec($index, [string]$pid_) {
    foreach ($p in @($index.persons)) { if ($p.personId -eq $pid_) { return $p } }
    return $null
}
function Get-PersonFaces($index, [string]$pid_) {
    $out = @()
    foreach ($vprop in $index.videos.PSObject.Properties) {
        foreach ($f in @($vprop.Value.faces)) {
            $fp = if ($null -eq $f.personId) { '' } else { "$($f.personId)" }
            if ($fp -eq $pid_) { $out += $f }
        }
    }
    return $out
}
function Poll-Index([string]$copyDir, [string]$hubFileName, [int]$seconds, [scriptblock]$pred) {
    $deadline = (Get-Date).AddSeconds($seconds)
    $last = $null
    while ((Get-Date) -lt $deadline) {
        $r = Read-CopyIndex $copyDir $hubFileName 3
        if ($null -ne $r.Json) {
            $last = $r.Json
            try { if (& $pred $r.Json) { return @{ Ok = $true; Index = $r.Json } } } catch {}
        }
        Start-Sleep -Milliseconds 600
    }
    return @{ Ok = $false; Index = $last }
}
function Poll-FileCond([int]$seconds, [scriptblock]$pred) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $deadline) {
        try { if (& $pred) { return $true } } catch {}
        Start-Sleep -Milliseconds 700
    }
    return $false
}
# Prepare a fresh fixture COPY. Rewrites ONLY the copy's .vha2:
# inputDirs := exactly {0: ExactInput, watch=false}; faceSettings.
# modelPack := $pack (aligned / chosen); enabled := $enabled when
# $null keeps the source value. Asserts by re-reading the copy.
function Prepare-Copy([string]$destDir, [string]$pack, [object]$enabled, [bool]$keepFaces) {
    if (Test-Path $destDir) { Remove-Item $destDir -Recurse -Force }
    New-Item -ItemType Directory -Path $destDir | Out-Null
    $hubFileName = Split-Path $VcHub -Leaf
    Copy-Item $VcHub (Join-Path $destDir $hubFileName)
    $srcHub = Get-Content $VcHub -Raw | ConvertFrom-Json
    $assetDir = "vha-" + $srcHub.hubName
    Copy-Item (Join-Path $VcDir $assetDir) (Join-Path $destDir $assetDir) -Recurse
    if (-not $keepFaces) {
        $facesDir = Join-Path $destDir (Join-Path $assetDir 'faces')
        if (Test-Path $facesDir) { Remove-Item $facesDir -Recurse -Force }
    }
    $destHub = Join-Path $destDir $hubFileName
    $h = Get-Content $destHub -Raw | ConvertFrom-Json
    $h.inputDirs = [pscustomobject]@{ '0' = [pscustomobject]@{ path = $ExactInput; watch = $false } }
    if ($null -eq $h.faceSettings -or $h.faceSettings -isnot [pscustomobject]) {
        $h | Add-Member -NotePropertyName faceSettings -NotePropertyValue ([pscustomobject]@{}) -Force
    }
    $h.faceSettings.modelPack = $pack
    if ($null -ne $enabled) { $h.faceSettings.enabled = [bool]$enabled }
    $hubText = $h | ConvertTo-Json -Depth 100
    [System.IO.File]::WriteAllText($destHub, $hubText, (New-Object System.Text.UTF8Encoding($false)))
    # Assert pre-launch by re-reading the copy .vha2.
    $re = (Get-Content $destHub -Raw | ConvertFrom-Json)
    $dirs = @($re.inputDirs.PSObject.Properties)
    if ($dirs.Count -ne 1) { throw "copy inputDirs count != 1: $($dirs.Count) ($destDir)" }
    $p0 = "$($dirs[0].Value.path)"
    if ($p0 -ne $ExactInput) { throw "copy inputDirs[0] != exact designated string: [$p0] expected [$ExactInput]" }
    if ($p0 -match 'aniota') { throw "copy inputDirs references aniota (forbidden)" }
    if ("$($re.faceSettings.modelPack)" -ne $pack) { throw "copy faceSettings.modelPack != $pack after rewrite" }
    $note += "preparedCopy=$destDir pack=$pack enabled=$($re.faceSettings.enabled) keepFaces=$keepFaces inputDirs=$p0"
    return @{ HubPath = $destHub; HubFileName = $hubFileName; IndexJson = $re }
}
function Find-ComboBox([string]$ariaLabel) {
    foreach ($el in (Get-ElementsByType (Get-Root) 'ControlType.ComboBox')) {
        try { if ($el.Current.Name -eq $ariaLabel) { return $el } } catch {}
    }
    return $null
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
function Select-ComboOptionByKeyboard([string]$ariaLabel, [string]$targetText, [int]$fallbackDowns, [scriptblock]$verify = $null) {
    # Try strategies in order; stop at the first whose $verify passes.
    # (WebView2 native <select> popup behavior varies: UIA list items,
    # focused-select arrows, ExpandCollapse popup, slow click + keys.)
    $tried = @()
    $combo = Find-ComboBox $ariaLabel
    if ($null -eq $combo) { return "combo-not-found:$ariaLabel" }
    # M1: focus + arrow keys (closed select).
    try {
        $combo.SetFocus()
        Start-Sleep -Milliseconds 400
        Send-SelectKeys $fallbackDowns
        $tried += 'focus-keys'
        if ($verify -and (& $verify)) { return "focus-keys downs=$fallbackDowns" }
    } catch { $tried += "focus-keys-err:$_" }
    # M2: ExpandCollapse, then click/Select the popup ListItem.
    try {
        $combo = Find-ComboBox $ariaLabel
        $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
        Start-Sleep -Milliseconds 900
        $rootEl = [System.Windows.Automation.AutomationElement]::RootElement
        $foundItem = $null
        $children = $rootEl.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition)
        foreach ($win in $children) {
            try {
                if ([IntPtr]$win.Current.NativeWindowHandle -eq $script:Hwnd) { continue }
                foreach ($it in (Get-ElementsByType $win 'ControlType.ListItem')) {
                    try { if ($it.Current.Name -eq $targetText) { $foundItem = $it; break } } catch {}
                }
                if ($null -ne $foundItem) { break }
            } catch {}
        }
        if ($null -eq $foundItem) {
            foreach ($it in (Get-ElementsByType (Get-Root) 'ControlType.ListItem')) {
                try { if ($it.Current.Name -eq $targetText) { $foundItem = $it; break } } catch {}
            }
        }
        if ($null -ne $foundItem) {
            try {
                $foundItem.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
                $tried += 'expand-selectitem'
            } catch {
                $null = Click-ElementCenter $foundItem
                $tried += 'expand-clickitem'
            }
            Start-Sleep -Milliseconds 800
            if ($verify -and (& $verify)) { return "expand downs=$fallbackDowns ($($tried[-1]))" }
        } else { $tried += 'expand-noitem' }
        try { [System.Windows.Forms.SendKeys]::SendWait('{ESC}') } catch {}
        Start-Sleep -Milliseconds 400
    } catch { $tried += "expand-err:$_" }
    # M3: slow mouse click (open popup) + arrow keys.
    try {
        $combo = Find-ComboBox $ariaLabel
        $c = Element-Center $combo
        Mouse-Move $c.X $c.Y
        [Win32T10]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 350
        [Win32T10]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 900
        Send-SelectKeys $fallbackDowns
        $tried += "slowclick-keys ci=$($c.X),$($c.Y)"
        if ($verify -and (& $verify)) { return "slowclick-keys downs=$fallbackDowns" }
    } catch { $tried += "slowclick-err:$_" }
    return "all-failed tried=$($tried -join '|')"
}
function Get-WatcherFaceButtons($root) {
    # Detected-faces viewer face buttons carry a time label (m:ss).
    $out = @()
    foreach ($b in (Get-Buttons $root)) {
        try {
            if ($b.Current.Name -match "^\d+:\d{2}" -or $b.Current.Name -match "^$FalseDetWord \d+:\d{2}") { $out += $b }
        } catch {}
    }
    $sorted = @($out | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
    return $sorted
}
function CtrlClick-ViewerFace([string]$timeLabel) {
    # Scroll the viewer face button into view, re-find it (rects go
    # stale after scroll/rerender), then Ctrl+mouse-click its center.
    $btn = $null
    foreach ($b in @(Get-WatcherFaceButtons (Get-Root))) {
        if ("$($b.Current.Name)".Contains($timeLabel)) { $btn = $b; break }
    }
    if ($null -eq $btn) { return "notfound:$timeLabel" }
    $sc = Scroll-IntoView $btn
    Start-Sleep -Milliseconds 700
    foreach ($b in @(Get-WatcherFaceButtons (Get-Root))) {
        if ("$($b.Current.Name)".Contains($timeLabel)) { $btn = $b; break }
    }
    return "scroll=$sc " + (Click-ElementWithVk $btn 0x11)
}
function PlainInvoke-ViewerFace([string]$timeLabel) {
    $btn = $null
    foreach ($b in @(Get-WatcherFaceButtons (Get-Root))) {
        if ("$($b.Current.Name)".Contains($timeLabel)) { $btn = $b; break }
    }
    if ($null -eq $btn) { return "notfound:$timeLabel" }
    $null = Scroll-IntoView $btn
    Start-Sleep -Milliseconds 500
    foreach ($b in @(Get-WatcherFaceButtons (Get-Root))) {
        if ("$($b.Current.Name)".Contains($timeLabel)) { $btn = $b; break }
    }
    try { Invoke-Element $btn; return 'invoke' } catch { return (Click-ElementCenter $btn) }
}

$pass = $false
$corePass = $false
$task4Results = @()
$optionalResult = 'skipped-core-not-pass'
$proc = $null
$prevPortable = $env:PORTABLE_EXECUTABLE_DIR
try {
    if (-not (Test-Path $Exe)) { throw "exe not found: $Exe" }
    foreach ($f in @($VcHub, $VcSettings, $SrcDir)) {
        if (-not (Test-Path $f)) { throw "guard/source path missing: $f" }
    }
    $freeGB = [Math]::Round((Get-PSDrive C).Free / 1GB, 1)
    $note += "diskFreeGB=$freeGB vcHubPathUsed=$VcHub downloadsHubExists=$(Test-Path $DownloadsVcHub)"
    $vcHubShaBefore = (Get-FileHash $VcHub -Algorithm SHA256).Hash
    $vcSettingsShaBefore = (Get-FileHash $VcSettings -Algorithm SHA256).Hash
    $note += "vcHubShaBefore=$vcHubShaBefore vcSettingsShaBefore=$vcSettingsShaBefore vcSettingsPathUsed=$VcSettings"
    if ($vcHubShaBefore -ne $KnownHubSha) { throw "guarded hub SHA differs from known 2BBF... value BEFORE journey" }

    # Fresh portable settings COPY (app never touches the original).
    if (Test-Path $Portable) { Remove-Item $Portable -Recurse -Force }
    New-Item -ItemType Directory -Path $Portable | Out-Null
    Copy-Item $VcSettings $TestSettings
    $note += "tempSettingsCopySha=$((Get-FileHash $TestSettings -Algorithm SHA256).Hash)"

    # Copy index modelId -> aligned pack (face.rs pack_info mapping).
    $guardedIndex = Join-Path $VcDir 'vha-gerrardon\faces\index.json'
    if (-not (Test-Path $guardedIndex)) {
        $tmpIdx = Join-Path $env:TEMP 'opencode\visual-check2\vha-gerrardon\faces\index.json'
        $guardedIndex = $tmpIdx
    }
    $idxSrc = Get-Content $guardedIndex -Raw | ConvertFrom-Json
    $modelId = "$($idxSrc.modelId)"
    if (-not $PackByModelId.ContainsKey($modelId)) { throw "unknown index modelId: $modelId" }
    $alignedPack = $PackByModelId[$modelId]
    $note += "guardedIndex=$guardedIndex modelId=$modelId alignedPack=$alignedPack persons=$(@($idxSrc.persons).Count)"

    $prep1 = Prepare-Copy $Copy1Dir $alignedPack $null $true
    $prep2 = Prepare-Copy $Copy2Dir $alignedPack $null $true
    $hub1 = $prep1.HubPath; $hubFileName = $prep1.HubFileName
    $note += "copy1Hub=$hub1 copy2Hub=$($prep2.HubPath)"

    $env:PORTABLE_EXECUTABLE_DIR = $Portable

    # ---------- Launch ----------
    $l1 = Launch-App; $proc = $l1.Proc
    $note += "launch hwnd=$($script:Hwnd) pid=$($proc.Id)"
    Save-FullScreenshot (Shot 'task10-00-launch.png')

    # ---------- Open fixture copy 1 ----------
    $dlgCount = Open-HubViaDialog $proc $hub1
    $note += "openCopy1Dialogs=$dlgCount"
    $grid = Wait-Text (Get-Root) $NeedleGrid1 20
    $note += "gridAfterOpen=[$grid]"
    if ($null -eq $grid) { throw "grid 'rendering 0..1 of 1' not found after opening copy1" }
    $p1 = Wait-Text (Get-Root) 'Person 1' 25
    $p4 = Wait-Text (Get-Root) 'Person 4' 25
    $note += "sidebarPerson1=[$p1] sidebarPerson4=[$p4]"
    if ($null -eq $p1 -or $null -eq $p4) { throw "sidebar persons Person 1 / Person 4 not both shown" }
    [void][Win32T10]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 1200
    Save-FullScreenshot (Shot 'task10-01-sidebar-2persons.png')
    Log-Step 'open-copy1-sidebar' 'PASS' "grid=[$grid] dialogs=$dlgCount"

    # ---------- Sidebar filter narrows grid + toolbar clear chip ----------
    $root = Get-Root
    $side4 = @(Find-TextsContaining $root 'Person 4')
    if ($side4.Count -eq 0) { throw "sidebar Person 4 text not found for filter click" }
    # Sidebar is the left column: prefer the leftmost Person 4 text.
    $side4 = @($side4 | Sort-Object { $_.Current.BoundingRectangle.X })
    $ci = Click-ElementCenter $side4[0]
    $note += "sidebarFilterClick=$ci"
    $grid0 = Wait-Text (Get-Root) $NeedleGrid0 15
    $chip = Wait-Button (Get-Root) $ChipPrefix 15
    $note += "filteredGrid=[$grid0] chipVisible=$chip"
    if ($null -eq $grid0) { throw "grid did not narrow to 0..0 after sidebar filter" }
    if (-not $chip) { throw "toolbar clear chip not visible while filter active" }
    [void][Win32T10]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 600
    Save-FullScreenshot (Shot 'task10-02-filter-chip.png')
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $ChipPrefix)) { throw "clear chip button not invoked" }
    $gridBack = Wait-Text (Get-Root) $NeedleGrid1 15
    $note += "gridAfterChipClear=[$gridBack]"
    if ($null -eq $gridBack) { throw "grid did not restore to 0..1 after chip clear" }
    Log-Step 'sidebar-filter-and-chip-clear' 'PASS' "narrowed=[$grid0] clearedTo=[$gridBack]"

    # ---------- Persons screen renders 2 cards ----------
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnViewAll)) {
        if (-not (Invoke-ButtonByName $root $BtnPersons)) { throw "view-all/persons nav not invoked" }
        $note += "personsNav=header-persons-button"
    } else { $note += "personsNav=sidebar-view-all" }
    $backBtn = Wait-Button (Get-Root) $BackHome 15
    $c11 = Wait-Text (Get-Root) "$FacesWord 11 $CountWord" 15
    $c10 = Wait-Text (Get-Root) "$FacesWord 10 $CountWord" 15
    $note += "personsScreen back=$backBtn card11=[$c11] card10=[$c10]"
    if (-not $backBtn -or $null -eq $c11 -or $null -eq $c10) { throw "Persons screen cards (11/10 faces) not rendered" }
    [void][Win32T10]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 600
    Save-FullScreenshot (Shot 'task10-03-persons-screen.png')
    Log-Step 'persons-screen-2-cards' 'PASS' "card11=[$c11] card10=[$c10]"

    # ---------- Rename p000001 (persisted) ----------
    $root = Get-Root
    $nameEls = @(Find-TextsExact $root 'Person 1')
    if ($nameEls.Count -eq 0) { throw "Person 1 name element not found for rename" }
    $ci = Click-ElementCenter $nameEls[0]
    Start-Sleep -Milliseconds 900
    $root = Get-Root
    $edits = @(Get-ElementsByType $root 'ControlType.Edit')
    $note += "renameClick=$ci editsAfterClick=$($edits.Count)"
    if ($edits.Count -lt 1) { throw "rename edit did not appear after clicking Person 1" }
    $ec = Click-ElementCenter $edits[0]
    [System.Windows.Forms.SendKeys]::SendWait('^a')
    Start-Sleep -Milliseconds 200
    [System.Windows.Forms.SendKeys]::SendWait($RenamedName)
    Start-Sleep -Milliseconds 500
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    $renamerPred = {
        param($idx)
        $p = Get-PersonRec $idx 'p000001'
        $p -and "$($p.name)" -eq $RenamedName
    }
    $renRes = Poll-Index $Copy1Dir $hubFileName 8 $renamerPred
    if (-not $renRes.Ok) {
        # Retry 1: refocus the still-open edit and press Enter again.
        $editsNow = @(Get-ElementsByType (Get-Root) 'ControlType.Edit')
        if ($editsNow.Count -ge 1) {
            $null = Click-ElementCenter $editsNow[0]
            Start-Sleep -Milliseconds 300
            [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
            $renRes = Poll-Index $Copy1Dir $hubFileName 8 $renamerPred
        }
        $note += "renameRetryEnterPersisted=$($renRes.Ok) editsNow=$($editsNow.Count)"
    }
    if (-not $renRes.Ok) {
        # Retry 2: blur-commit path (click neutral title text).
        $editsNow2 = @(Get-ElementsByType (Get-Root) 'ControlType.Edit')
        if ($editsNow2.Count -ge 1) {
            $titleEls2 = @(Find-PersonsTitle (Get-Root))
            if ($titleEls2.Count -ge 1) { $null = Click-ElementCenter $titleEls2[0] }
            Start-Sleep -Milliseconds 400
            $renRes = Poll-Index $Copy1Dir $hubFileName 10 $renamerPred
        }
        $note += "renameRetryBlurPersisted=$($renRes.Ok)"
    }
    $note += "renameEditClick=$ec renamePersisted=$($renRes.Ok)"
    if (-not $renRes.Ok) { throw "rename of p000001 did not persist to copy index.json" }
    Save-FullScreenshot (Shot 'task10-04-renamed.png')
    Log-Step 'rename-p000001' 'PASS' "name=$RenamedName edits=$($edits.Count)"

    # ---------- Hide + unhide p000001 (persisted) ----------
    $root = Get-Root
    $hideBtn = Find-ButtonNearText $root $RenamedName $HideWord
    if ($null -eq $hideBtn) { throw "Hide button near renamed card not found" }
    Invoke-Element $hideBtn
    $hideRes = Poll-Index $Copy1Dir $hubFileName 20 {
        param($idx)
        $p = Get-PersonRec $idx 'p000001'
        $p -and $p.hidden -eq $true
    }
    $note += "hidePersisted=$($hideRes.Ok)"
    if (-not $hideRes.Ok) { throw "hide of p000001 did not persist" }
    Save-FullScreenshot (Shot 'task10-05-hidden.png')
    $root = Get-Root
    $unhideBtn = Find-ButtonNearText $root $RenamedName $UnhideWord
    if ($null -eq $unhideBtn) { $unhideBtn = @(Find-ButtonsByName $root $UnhideWord)[0] }
    if ($null -eq $unhideBtn) { throw "Unhide button not found after hide" }
    Invoke-Element $unhideBtn
    $unhideRes = Poll-Index $Copy1Dir $hubFileName 20 {
        param($idx)
        $p = Get-PersonRec $idx 'p000001'
        $p -and $p.hidden -eq $false
    }
    $note += "unhidePersisted=$($unhideRes.Ok)"
    if (-not $unhideRes.Ok) { throw "unhide of p000001 did not persist" }
    Log-Step 'hide-unhide-p000001' 'PASS' "hidden=true->false persisted both"

    # ---------- Detected-faces viewer: counts across persons (21) ----------
    $faceCounts = @{}
    foreach ($pair in @(@('p000001', $RenamedName), @('p000004', 'Person 4'))) {
        $pid_ = $pair[0]; $anchor = $pair[1]
        $root = Get-Root
        $vbtn = Find-ButtonNearText $root $anchor $DetectedFaces
        if ($null -eq $vbtn) { throw "Detected faces button near $anchor not found" }
        Invoke-Element $vbtn
        $hdr = Wait-Text (Get-Root) "${DetectedFaces}: $anchor" 20
        $note += "viewerOpen pid=$pid_ header=[$hdr]"
        if ($null -eq $hdr) { throw "viewer header for $pid_ not shown" }
        Start-Sleep -Milliseconds 1500
        $root = Get-Root
        $vfaces = @(Get-WatcherFaceButtons $root)
        $faceCounts[$pid_] = $vfaces.Count
        $note += "viewerFaceCount pid=$pid_ count=$($vfaces.Count) labels=$(($vfaces | ForEach-Object { try { $_.Current.Name } catch { '?' } }) -join '|')"
        if ($pid_ -eq 'p000004') {
            [void][Win32T10]::SetForegroundWindow($script:Hwnd)
            Start-Sleep -Milliseconds 500
            Save-FullScreenshot (Shot 'task10-06-viewer-p000004.png')
        } else {
            $closeBtn = $null
            foreach ($b in (Find-ButtonsByName (Get-Root) $CloseDetected)) { $closeBtn = $b; break }
            if ($null -eq $closeBtn) {
                foreach ($b in (Find-ButtonsByName (Get-Root) ([char]0xD7))) { $closeBtn = $b; break }
            }
            if ($null -ne $closeBtn) { try { Invoke-Element $closeBtn } catch {} }
            Start-Sleep -Milliseconds 900
        }
    }
    $totalViewer = [int]$faceCounts['p000001'] + [int]$faceCounts['p000004']
    $note += "viewerTotalAcrossPersons=$totalViewer (p000001=$($faceCounts['p000001']) p000004=$($faceCounts['p000004']))"
    if ($totalViewer -ne 21) { throw "viewer faces across persons != 21 (got $totalViewer)" }
    Log-Step 'viewer-counts-21' 'PASS' "p000001=$($faceCounts['p000001']) p000004=$($faceCounts['p000004'])"

    # Viewer for p000004 is still open (second loop left it open).
    # ---------- Pin representative via plain click (p000004) ----------
    $root = Get-Root
    $vfaces = @(Get-WatcherFaceButtons $root)
    if ($vfaces.Count -lt 2) { throw "p000004 viewer face buttons missing at pin step" }
    $idxNow = (Read-CopyIndex $Copy1Dir $hubFileName 10).Json
    $p4Faces = @(Get-PersonFaces $idxNow 'p000004')
    $pinBtn = $vfaces[0]
    $pinTime = "$($pinBtn.Current.Name)"
    $pinSecs = $null
    if ($pinTime -match '^(\d+):(\d{2})') { $pinSecs = [int]$Matches[1] * 60 + [int]$Matches[2] }
    $pinFace = $null
    foreach ($f in $p4Faces) {
        if ([Math]::Floor([double]$f.t) -eq $pinSecs) { $pinFace = "$($f.faceId)"; break }
    }
    $note += "pinTargetButton=[$pinTime] secs=$pinSecs faceId=$pinFace"
    if ($null -eq $pinFace) { throw "could not map pin button time to a p000004 faceId" }
    $sc = Scroll-IntoView $pinBtn
    Start-Sleep -Milliseconds 700
    $pinHow = 'invoke'
    try { Invoke-Element $pinBtn } catch { $pinHow = 'mouse-fallback'; $null = Click-ElementCenter $pinBtn }
    $ci = "scroll=$sc how=$pinHow selectedAfter=$(Wait-Text (Get-Root) "${SelectedWord}: 1" 6)"
    $pinRes = Poll-Index $Copy1Dir $hubFileName 20 {
        param($idx)
        $p = Get-PersonRec $idx 'p000004'
        $p -and "$($p.representativeFaceId)" -eq $pinFace
    }
    $note += "pinClick=$ci pinPersisted=$($pinRes.Ok)"
    if (-not $pinRes.Ok) { throw "plain-click pin did not persist representativeFaceId=$pinFace" }
    Save-FullScreenshot (Shot 'task10-07-pinned.png')
    Log-Step 'pin-representative' 'PASS' "face=$pinFace button=[$pinTime]"

    # ---------- Exclude faces (bulk), then restore (bulk) ----------
    # Oracle (fix round 1, review ruling): the pin step above leaves
    # viewer selection = {pinFace} (Selected: 1). Viewer semantics:
    # Ctrl+click toggles a face INTO the selection (add), plain click
    # replaces it. Ctrl-clicking a second face onto that 1-selection
    # must therefore yield Selected: 2. The first definitive run
    # waited for Selected: 1 here, rejected the correct state, and
    # its plain-click fallback collapsed the selection before Mark;
    # the disk-proven exclude in that run was single-face only.
    $root = Get-Root
    $vfaces = @(Get-WatcherFaceButtons $root)
    $exBtn = $vfaces[1]
    $exTime = "$($exBtn.Current.Name)"
    $exSecs = $null
    if ($exTime -match '^(\d+):(\d{2})') { $exSecs = [int]$Matches[1] * 60 + [int]$Matches[2] }
    $exFace = $null
    foreach ($f in $p4Faces) {
        if ([Math]::Floor([double]$f.t) -eq $exSecs) { $exFace = "$($f.faceId)"; break }
    }
    $pinTimeLabel = '{0}:{1:00}' -f [Math]::Floor([double]$pinSecs / 60), ([int]$pinSecs % 60)
    $note += "excludeTargetButton=[$exTime] secs=$exSecs faceId=$exFace pinFace=$pinFace pinTimeLabel=$pinTimeLabel"
    if ($null -eq $exFace) { throw "could not map exclude button time to a p000004 faceId" }
    $selBeforeEx = Test-TextPresent (Get-Root) "${SelectedWord}:"
    $expectedAfterCtrlEx = if ("$selBeforeEx" -like "*${SelectedWord}: 1*") { 2 } else { 1 }
    $ci = CtrlClick-ViewerFace $exTime
    $selEx = Wait-Text (Get-Root) "${SelectedWord}: $expectedAfterCtrlEx" 8
    $ctrlBulkExOk = ($null -ne $selEx) -and ($expectedAfterCtrlEx -eq 2)
    $bulkEx = $ctrlBulkExOk
    $note += "viewerCtrlClick=$ci selBeforeEx=[$selBeforeEx] expectedAfter=$expectedAfterCtrlEx ctrlBulkExOk=$ctrlBulkExOk selectedText=[$selEx]"
    if (-not $ctrlBulkExOk) {
        # Fallback: plain click selects the target alone (and pins it;
        # recorded). Bulk is then NOT claimed for this run.
        $ci2 = PlainInvoke-ViewerFace $exTime
        $selEx = Wait-Text (Get-Root) "${SelectedWord}: 1" 8
        $note += "viewerPlainSelectFallback=$ci2 selectedText=[$selEx] (ctrl path not confirmed this attempt; single-face fallback)"
    }
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $MarkFalseWord)) { throw "Mark false detection button not invoked" }
    $exRes = Poll-Index $Copy1Dir $hubFileName 20 {
        param($idx)
        $list = @($idx.excludedFaces | ForEach-Object { "$_" })
        if ($bulkEx) {
            ($list -contains $exFace) -and ($list -contains $pinFace)
        } else {
            $list -contains $exFace
        }
    }
    $note += "excludePersisted=$($exRes.Ok) bulkEx=$bulkEx excludedFaces=$(try { (@((Read-CopyIndex $Copy1Dir $hubFileName 5).Json.excludedFaces) -join '|') } catch { '?' })"
    if (-not $exRes.Ok) { throw "exclude did not persist (bulk=$bulkEx faces=$pinFace,$exFace)" }
    Save-FullScreenshot (Shot 'task10-08-excluded.png')
    # Restore (bulk): the Mark handler cleared the viewer selection,
    # so Ctrl-add pin face -> Selected: 1, Ctrl-add target -> Selected: 2.
    $ciA = CtrlClick-ViewerFace $pinTimeLabel
    $selRA = Wait-Text (Get-Root) "${SelectedWord}: 1" 8
    $ciB = CtrlClick-ViewerFace $exTime
    $selRB = Wait-Text (Get-Root) "${SelectedWord}: 2" 8
    $ctrlBulkReOk = ($null -ne $selRA) -and ($null -ne $selRB)
    $bulkRe = $ctrlBulkReOk
    $restoreReady2 = $null -ne (Test-TextPresent (Get-Root) "$RestoreWord (2)")
    $note += "restoreCtrlA=$ciA selA=[$selRA] restoreCtrlB=$ciB selB=[$selRB] ctrlBulkReOk=$ctrlBulkReOk restoreReady2=$restoreReady2"
    $reRes = $null
    if ($bulkRe) {
        $root = Get-Root
        if (-not (Invoke-ButtonByName $root $RestoreWord)) { throw "Restore button not invoked (bulk)" }
        $reRes = Poll-Index $Copy1Dir $hubFileName 20 {
            param($idx)
            $list = @($idx.excludedFaces | ForEach-Object { "$_" })
            -not (($list -contains $exFace) -or ($list -contains $pinFace))
        }
        $note += "restorePersisted=$($reRes.Ok) bulkRe=true"
        if (-not $reRes.Ok) { throw "bulk restore did not persist for both faces" }
    } else {
        # Fallback: restore each excluded face singly via plain select.
        # (Only faces actually excluded in this run are in scope.)
        $fallbackFaces = if ($bulkEx) { @(@($pinTimeLabel, $pinFace), @($exTime, $exFace)) } else { @(@($exTime, $exFace)) }
        $allOk = $true
        foreach ($pair in $fallbackFaces) {
            $lbl = $pair[0]; $fid = $pair[1]
            $how = PlainInvoke-ViewerFace $lbl
            $selOne = Wait-Text (Get-Root) "${SelectedWord}: 1" 8
            $root = Get-Root
            if (-not (Invoke-ButtonByName $root $RestoreWord)) { throw "Restore button not invoked (fallback $fid)" }
            $oneRes = Poll-Index $Copy1Dir $hubFileName 20 {
                param($idx)
                $list = @($idx.excludedFaces | ForEach-Object { "$_" })
                -not ($list -contains $fid)
            }
            $note += "restoreFallback face=$fid how=$how sel=[$selOne] persisted=$($oneRes.Ok)"
            if (-not $oneRes.Ok) { $allOk = $false }
        }
        if (-not $allOk) { throw "fallback restore did not persist for all excluded faces" }
        $reRes = @{ Ok = $true }
    }
    Log-Step 'exclude-restore' 'PASS' "faces=$pinFace,$exFace bulkExclude=$bulkEx bulkRestore=$bulkRe ctrlExOk=$ctrlBulkExOk ctrlReOk=$ctrlBulkReOk persistedBoth=true"

    # Close the viewer (groups panel next).
    $root = Get-Root
    $closeBtn = $null
    foreach ($b in (Find-ButtonsByName $root $CloseDetected)) { $closeBtn = $b; break }
    if ($null -ne $closeBtn) { try { Invoke-Element $closeBtn } catch {} }
    Start-Sleep -Milliseconds 800

    # ---------- Split one p000004 group to a new person ----------
    $idxBefore = (Read-CopyIndex $Copy1Dir $hubFileName 10).Json
    # Expected UI order: face-count desc. First p000004 group = largest.
    $p4FacesNow = @(Get-PersonFaces $idxBefore 'p000004')
    $grpCounts = @{}
    foreach ($f in $p4FacesNow) { $k = "$($f.groupId)"; if (-not $grpCounts.ContainsKey($k)) { $grpCounts[$k] = 0 }; $grpCounts[$k]++ }
    $note += "p000004GroupsBefore=$(($grpCounts.GetEnumerator() | ForEach-Object { "$($_.Key):$($_.Value)" }) -join '|')"
    $root = Get-Root
    $grpBtn = Find-ButtonNearText $root 'Person 4' $GroupsWord
    if ($null -eq $grpBtn) { throw "Groups button near Person 4 not found" }
    Invoke-Element $grpBtn
    $grpHdr = Wait-Text (Get-Root) "${GroupsWord}: Person 4" 15
    $note += "groupsPanelHeader=[$grpHdr]"
    if ($null -eq $grpHdr) { throw "groups panel for p000004 did not open" }
    Start-Sleep -Milliseconds 1000
    $root = Get-Root
    $gCbs = @(Get-CheckBoxes $root)
    $note += "groupCheckBoxes=$($gCbs.Count)"
    if ($gCbs.Count -lt 1) { throw "no group checkboxes in expanded panel" }
    $gCbs = @($gCbs | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
    $tog = Toggle-CheckBoxEl $gCbs[0]
    $moveCombo = $null
    $waitCombo = Poll-FileCond 10 {
        $r = Get-Root
        $found = $false
        foreach ($el in (Get-ElementsByType $r 'ControlType.ComboBox')) {
            try { if ($el.Current.Name -eq $MoveGroupsTo) { $found = $true } } catch {}
        }
        $found
    }
    $note += "splitGroupToggle=$tog moveComboAppeared=$waitCombo"
    if (-not $waitCombo) { throw "move-to combo did not appear after group select" }
    $selHow = Select-ComboOptionByKeyboard $MoveGroupsTo $NewPersonSplit 1 {
        @(Find-ButtonsByName (Get-Root) $SplitWord).Count -ge 1
    }
    $note += "splitSelect=$selHow"
    Start-Sleep -Milliseconds 900
    $root = Get-Root
    $splitBtnPresent = @(Find-ButtonsByName $root $SplitWord).Count
    $note += "splitButtonPresent=$splitBtnPresent"
    if ($splitBtnPresent -lt 1) {
        $null = Dump-UIA 'after-split-select'
        throw "Split button not shown after selecting New person (split)"
    }
    if (-not (Invoke-ButtonByName $root $SplitWord)) { throw "Split button not invoked" }
    Start-Sleep -Milliseconds 700
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $MoveConfirm)) { throw "Confirm (split) button not invoked" }
    $splitRes = Poll-Index $Copy1Dir $hubFileName 25 {
        param($idx)
        $ids = @($idx.persons | ForEach-Object { "$($_.personId)" })
        ($ids -contains 'p000001') -and ($ids -contains 'p000004') -and ($idx.persons.Count -eq 3)
    }
    $idxAfterSplit = $splitRes.Index
    $newPerson = $null
    if ($idxAfterSplit) {
        foreach ($p in @($idxAfterSplit.persons)) {
            if ($p.personId -notin @('p000001', 'p000004')) { $newPerson = $p }
        }
    }
    $newFaces = if ($newPerson) { @(Get-PersonFaces $idxAfterSplit "$($newPerson.personId)").Count } else { -1 }
    $p4FacesLeft = if ($idxAfterSplit) { @(Get-PersonFaces $idxAfterSplit 'p000004').Count } else { -1 }
    $note += "splitPersisted=$($splitRes.Ok) newPerson=$(if ($newPerson) { $newPerson.personId } else { 'NONE' }) newFaceCount=$newFaces p000004FacesLeft=$p4FacesLeft"
    if (-not $splitRes.Ok -or $null -eq $newPerson) { throw "split did not create a new person in copy index" }
    if (-not ($newFaces -gt 0 -and $newFaces -lt 11)) { throw "split-off person is not a proper subset (faces=$newFaces)" }
    [void][Win32T10]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 500
    Save-FullScreenshot (Shot 'task10-09-split-done.png')
    Log-Step 'split-group' 'PASS' "newPerson=$($newPerson.personId) faces=$newFaces properSubsetOf11=true"
    $newPersonId = "$($newPerson.personId)"
    $newPersonLabel = "Person " + ([int]($newPersonId -replace '\D', ''))
    if ("$($newPerson.name)") { $newPersonLabel = "$($newPerson.name)" }

    # ---------- Move a p000004 group to unassigned, then back ----------
    $idxBefore2 = (Read-CopyIndex $Copy1Dir $hubFileName 10).Json
    $p4FacesB = @(Get-PersonFaces $idxBefore2 'p000004')
    $grpCounts2 = @{}
    foreach ($f in $p4FacesB) { $k = "$($f.groupId)"; if (-not $grpCounts2.ContainsKey($k)) { $grpCounts2[$k] = 0 }; $grpCounts2[$k]++ }
    $note += "p000004GroupsBeforeMove=$(($grpCounts2.GetEnumerator() | ForEach-Object { "$($_.Key):$($_.Value)" }) -join '|')"
    $root = Get-Root
    $gCbs = @(Get-CheckBoxes $root | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
    if ($gCbs.Count -lt 1) { throw "no group checkboxes at move-to-unassigned step" }
    $tog = Toggle-CheckBoxEl $gCbs[0]
    Start-Sleep -Milliseconds 700
    $selHow = Select-ComboOptionByKeyboard $MoveGroupsTo $UnassignedWord 2 {
        Test-ButtonEnabled (Get-Root) $MoveWord
    }
    $note += "moveUnassignedToggle=$tog select=$selHow"
    Start-Sleep -Milliseconds 900
    $root = Get-Root
    $moveBtns = @(Find-ButtonsByName $root $MoveWord)
    $note += "moveButtonsFound=$($moveBtns.Count) names=$(($moveBtns | ForEach-Object { try { $_.Current.Name } catch {} }) -join '|')"
    if (-not (Invoke-ButtonByName $root $MoveWord)) { throw "Move button not invoked (unassigned)" }
    Start-Sleep -Milliseconds 700
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $MoveConfirm)) { throw "Confirm (move) button not invoked" }
    $unRes = Poll-Index $Copy1Dir $hubFileName 25 {
        param($idx)
        $un = @(Get-PersonFaces $idx '')
        $un.Count -gt 0
    }
    $unCount = if ($unRes.Index) { @(Get-PersonFaces $unRes.Index '').Count } else { -1 }
    $movedGroupIds = ''
    if ($unRes.Index) {
        $movedGroupIds = ((@(Get-PersonFaces $unRes.Index '') | ForEach-Object { "$($_.groupId)" } | Sort-Object -Unique) -join ',')
    }
    $note += "moveToUnassignedPersisted=$($unRes.Ok) unassignedFaces=$unCount groups=$movedGroupIds"
    if (-not $unRes.Ok) { throw "move-to-unassigned did not persist" }
    [void][Win32T10]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 500
    Save-FullScreenshot (Shot 'task10-10-unassigned.png')
    Log-Step 'move-to-unassigned' 'PASS' "unassignedFaces=$unCount"
    # Move it back to p000004 via the unassigned panel.
    $selHow2 = Select-ComboOptionByKeyboard $MoveUnassignedTo 'Person 4' 2 {
        $any = $false
        foreach ($b in @(Find-ButtonsByName (Get-Root) $MoveWord)) {
            try { if ($b.Current.IsEnabled) { $any = $true } } catch {}
        }
        $any
    }
    $note += "unassignedPanelSelect=$selHow2"
    Start-Sleep -Milliseconds 900
    $root = Get-Root
    $unMoveOk = $false
    # The unassigned row Move button: last $MoveWord button on screen.
    $moveBtns = @(Find-ButtonsByName $root $MoveWord | Sort-Object { $_.Current.BoundingRectangle.Y })
    if ($moveBtns.Count -ge 1) {
        try { Invoke-Element $moveBtns[$moveBtns.Count - 1]; $unMoveOk = $true } catch {}
    }
    $note += "unassignedMoveInvoked=$unMoveOk moveButtons=$($moveBtns.Count)"
    $backRes = Poll-Index $Copy1Dir $hubFileName 25 {
        param($idx)
        $un = @(Get-PersonFaces $idx '')
        $p4 = @(Get-PersonFaces $idx 'p000004')
        ($un.Count -eq 0) -and ($p4.Count -eq 3)
    }
    $note += "moveBackPersisted=$($backRes.Ok)"
    if (-not $backRes.Ok) { throw "move unassigned->p000004 did not persist to expected state (0 unassigned, 3 p000004 faces)" }
    Log-Step 'move-back-to-person' 'PASS' "unassigned=0 p000004Faces=3"

    # ---------- TASK4 gate: Ctrl+click card toggles merge selection ----------
    [void][Win32T10]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 400
    $root = Get-Root
    $cardImg = Get-CardImageNearAnchor $RenamedName
    $ctrlCardResult = 'FAIL-DEAD'
    $ctrlCardDetail = ''
    if ($null -ne $cardImg) {
        $sc3 = Scroll-IntoView $cardImg
        Start-Sleep -Milliseconds 700
        $cardImg = Get-CardImageNearAnchor $RenamedName
        $cc = "scroll=$sc3 " + (Click-ElementWithVk $cardImg 0x11)
        $merge1 = Wait-Text (Get-Root) "$MergeWord (1)" 8
        $root = Get-Root
        $stillPersons = $null -ne (Test-TextPresent $root $BackHome)
        if ($null -ne $merge1 -and $stillPersons) { $ctrlCardResult = 'PASS' }
        $ctrlCardDetail = "click=$cc merge1=[$merge1] stillPersons=$stillPersons"
        if (-not $stillPersons) {
            $ctrlCardResult = 'FAIL-DEAD(navigated)'
            $ctrlCardDetail += ' navigatedHome=true'
            # Return to Persons for the remaining steps.
            $null = Invoke-ButtonByName (Get-Root) $BtnPersons
            Start-Sleep -Milliseconds 900
            $null = Wait-Button (Get-Root) $BackHome 10
        }
    } else { $ctrlCardDetail = 'renamed card text not found' }
    $task4Results += "ctrlCardClick=$ctrlCardResult $ctrlCardDetail"
    Log-Step 'task4-ctrl-card-click' $ctrlCardResult $ctrlCardDetail
    # Cancel any merge mode the ctrl-click may have entered.
    $root = Get-Root
    if (@(Find-ButtonsByName $root $CancelWord).Count -ge 1) {
        $null = Invoke-ButtonByName $root $CancelWord
        Start-Sleep -Milliseconds 700
    }

    # ---------- TASK4 gate: Meta(Win)+click card ----------
    $root = Get-Root
    $cardImgM = Get-CardImageNearAnchor 'Person 4'
    $metaResult = 'FAIL-DEAD'
    $metaDetail = ''
    if ($null -ne $cardImgM) {
        $sc4 = Scroll-IntoView $cardImgM
        Start-Sleep -Milliseconds 700
        $cardImgM = Get-CardImageNearAnchor 'Person 4'
        $cc = "scroll=$sc4 " + (Click-ElementWithVk $cardImgM 0x5B)
        Start-Sleep -Milliseconds 1500
        try { Save-FullScreenshot (Shot 'task10-11-meta-click.png') } catch {}
        # Dismiss a possible Start menu with Esc targeted at foreground;
        # record whether it interfered.
        $root = Get-Root
        $mergeTxt = Test-TextPresent $root "$MergeWord ("
        $stillPersons = $null -ne (Test-TextPresent $root $BackHome)
        if ($null -ne $mergeTxt -and $stillPersons) { $metaResult = 'PASS' } else { $metaResult = 'FAIL-DEAD' }
        $metaDetail = "click=$cc mergeText=[$mergeTxt] stillPersons=$stillPersons"
        if (-not $stillPersons) {
            $metaDetail += ' navigatedOrLostScreen=true'
            try { [System.Windows.Forms.SendKeys]::SendWait("{ESC}") } catch {}
            Start-Sleep -Milliseconds 600
            [void][Win32T10]::SetForegroundWindow($script:Hwnd)
            $null = Invoke-ButtonByName (Get-Root) $BtnPersons
            Start-Sleep -Milliseconds 900
            $null = Wait-Button (Get-Root) $BackHome 10
            $metaDetail += " recoveredToPersons=$(Test-TextPresent (Get-Root) $BackHome)"
        }
    } else { $metaDetail = 'Person 4 card text not found' }
    $task4Results += "metaCardClick=$metaResult $metaDetail"
    Log-Step 'task4-meta-card-click' $metaResult $metaDetail
    $root = Get-Root
    if (@(Find-ButtonsByName $root $CancelWord).Count -ge 1 -and (Test-TextPresent $root $SelectAtLeast2)) {
        $null = Invoke-ButtonByName $root $CancelWord
        Start-Sleep -Milliseconds 700
    }

    # ---------- TASK4 gate: header-toggle merge checkboxes (double-toggle) ----------
    $root = Get-Root
    $hdrOk = Invoke-ButtonByName $root $MergePeople
    Start-Sleep -Milliseconds 1000
    $root = Get-Root
    $mergeCbs = @(Get-CheckBoxes $root | Sort-Object { $_.Current.BoundingRectangle.X }, { $_.Current.BoundingRectangle.Y })
    $note += "headerMergeToggleInvoked=$hdrOk mergeCheckBoxes=$($mergeCbs.Count)"
    $dblDetail = ''
    $dblOk = $false
    if ($mergeCbs.Count -ge 2) {
        $t1 = Toggle-CheckBoxEl $mergeCbs[0]
        Start-Sleep -Milliseconds 900
        $m1 = Test-TextPresent (Get-Root) "$MergeWord (1)"
        $t2 = Toggle-CheckBoxEl (@(Get-CheckBoxes (Get-Root) | Sort-Object { $_.Current.BoundingRectangle.X }, { $_.Current.BoundingRectangle.Y })[0])
        Start-Sleep -Milliseconds 900
        $m0 = Test-TextPresent (Get-Root) "$MergeWord (0)"
        $dblDetail = "first=$t1 merge1=[$m1] secondToggle=$t2 merge0=[$m0]"
        if ($null -ne $m1 -and $null -ne $m0) { $dblOk = $true }
    }
    $task4Results += "checkboxDoubleToggle=$(if ($dblOk) { 'PASS' } else { 'FAIL' }) $dblDetail"
    Log-Step 'task4-checkbox-double-toggle' $(if ($dblOk) { 'PASS' } else { 'FAIL' }) $dblDetail

    # ---------- TASK4 gate: payload-change arm reset ----------
    # Select 2 persons via checkboxes, arm the merge, then hide a
    # person (index refresh) and verify arm+selection cleared and
    # NO merge executed on disk.
    $selDetail = ''
    $cbArm1 = Get-CheckBoxNearAnchor $RenamedName
    $cbArm2 = Get-CheckBoxNearAnchor $newPersonLabel
    if ($null -ne $cbArm1 -and $null -ne $cbArm2) {
        $null = Toggle-CheckBoxEl $cbArm1
        $mAfter1 = Wait-Text (Get-Root) "$MergeWord (1)" 8
        $cbArm2 = Get-CheckBoxNearAnchor $newPersonLabel
        $null = Toggle-CheckBoxEl $cbArm2
        $mAfter2 = Wait-Text (Get-Root) "$MergeWord (2)" 8
        $selDetail = "mergeAfter1=[$mAfter1] mergeAfterSelect2=[$mAfter2]"
    } else { $selDetail = "armCheckBoxesMissing cb1=$($null -ne $cbArm1) cb2=$($null -ne $cbArm2)" }
    $armDetail = ''
    $armOk = $false
    $root = Get-Root
    if (Invoke-ButtonByName $root "$MergeWord (2)") {
        Start-Sleep -Milliseconds 900
        $armDetail = "armedText=$(Test-TextPresent (Get-Root) $ConfirmMerge)"
        if (Test-TextPresent (Get-Root) $ConfirmMerge) { $armOk = $true }
    }
    $personsBeforeArmTest = (Read-CopyIndex $Copy1Dir $hubFileName 10).Json.persons.Count
    # Hide p000004 (triggers index refresh + version bump).
    $root = Get-Root
    $hideBtn2 = Find-ButtonNearText $root 'Person 4' $HideWord
    $hideDetail = ''
    if ($null -ne $hideBtn2) {
        Invoke-Element $hideBtn2
        $hideDetail = 'hideInvoked=true'
    }
    $armResetOk = $false
    $armResetDetail = ''
    $deadline = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $deadline) {
        $r = Get-Root
        $m0 = Test-TextPresent $r "$MergeWord (0)"
        $cm = Test-TextPresent $r $ConfirmMerge
        if ($null -ne $m0 -and $null -eq $cm) { $armResetOk = $true; $armResetDetail = "merge0=[$m0] confirmGone=true"; break }
        Start-Sleep -Milliseconds 600
    }
    if (-not $armResetOk) {
        $armResetDetail = "merge0=[$(Test-TextPresent (Get-Root) "$MergeWord (0)")] confirm=[$(Test-TextPresent (Get-Root) $ConfirmMerge)]"
    }
    $idxArm = (Read-CopyIndex $Copy1Dir $hubFileName 10).Json
    $personsAfterArmTest = @($idxArm.persons).Count
    $noMerge = ($personsAfterArmTest -eq $personsBeforeArmTest)
    $armResetAll = $armOk -and $armResetOk -and $noMerge
    $task4Results += "armReset=$(if ($armResetAll) { 'PASS' } else { 'FAIL' }) armed=$armOk $armDetail $selDetail $hideDetail reset=$armResetOk $armResetDetail personsBefore=$personsBeforeArmTest personsAfter=$personsAfterArmTest noMerge=$noMerge"
    Log-Step 'task4-payload-arm-reset' $(if ($armResetAll) { 'PASS' } else { 'FAIL' }) "armed=$armOk resetOk=$armResetOk noMerge=$noMerge persons=$personsBeforeArmTest->$personsAfterArmTest"
    # Unhide p000004 again (restore pre-merge state).
    $root = Get-Root
    $unhide2 = Find-ButtonNearText $root 'Person 4' $UnhideWord
    if ($null -eq $unhide2) { $unhide2 = @(Find-ButtonsByName $root $UnhideWord)[0] }
    if ($null -ne $unhide2) { Invoke-Element $unhide2 }
    $un2 = Poll-Index $Copy1Dir $hubFileName 20 {
        param($idx)
        $p = Get-PersonRec $idx 'p000004'
        $p -and $p.hidden -eq $false
    }
    $note += "armResetUnhidePersisted=$($un2.Ok)"
    # Leave merge mode cleanly for the final merge step setup.
    $root = Get-Root
    if (@(Find-ButtonsByName $root $CancelWord).Count -ge 1 -and (Test-TextPresent $root $SelectAtLeast2)) {
        $null = Invoke-ButtonByName $root $CancelWord
        Start-Sleep -Milliseconds 700
    }

    # ---------- TASK4 gate: screen Esc -> Home ----------
    Start-Sleep -Milliseconds 400
    $root = Get-Root
    # Give the webview keyboard focus via UIA SetFocus (no click, so
    # no navigation side effect), then Esc. Two attempts: Back button
    # element, then the Persons title text element.
    $escAttempt = 'none'
    foreach ($attemptKind in @('back-button', 'title-text')) {
        $r2 = Get-Root
        $focusEl = $null
        if ($attemptKind -eq 'back-button') {
            $fb = @(Find-ButtonsByName $r2 $BackHome)
            if ($fb.Count -ge 1) { $focusEl = $fb[0] }
        } else {
            $ft = @(Find-PersonsTitle $r2)
            if ($ft.Count -ge 1) { $focusEl = $ft[0] }
        }
        if ($null -ne $focusEl) {
            try { $focusEl.SetFocus(); $escAttempt = $attemptKind } catch {}
        }
        Start-Sleep -Milliseconds 500
        [System.Windows.Forms.SendKeys]::SendWait("{ESC}")
        Start-Sleep -Milliseconds 1200
        if (Test-TextPresent (Get-Root) $NeedleGrid1) { break }
    }
    $root = Get-Root
    $homeAgain = Test-TextPresent $root $NeedleGrid1
    $personsGone = $null -eq (Test-TextPresent $root $BackHome)
    $escOk = ($null -ne $homeAgain -and $personsGone)
    $task4Results += "screenEsc=$(if ($escOk) { 'PASS' } else { 'FAIL' }) attempt=$escAttempt homeGrid=[$homeAgain] personsGone=$personsGone"
    Log-Step 'task4-screen-esc-home' $(if ($escOk) { 'PASS' } else { 'FAIL' }) "homeGrid=[$homeAgain] personsGone=$personsGone"
    # Back to Persons for the final merge.
    $null = Invoke-ButtonByName (Get-Root) $BtnPersons
    Start-Sleep -Milliseconds 900
    $null = Wait-Button (Get-Root) $BackHome 10

    # ---------- FINAL MERGE (destructive, last Persons edit) ----------
    # Merge the split-off person into p000001 via header-toggle
    # checkboxes. Identify checkbox order by card position: after
    # split, screen order is by videos desc then faces desc:
    # p000001 (10 faces), new person (8), p000004 (3) - all 1 video.
    # The merge checkboxes have no per-person UIA name, so select by
    # card order and verify through the Merge count + disk result.
    $idxPreMerge = (Read-CopyIndex $Copy1Dir $hubFileName 10).Json
    $note += "preMergePersons=$(($idxPreMerge.persons | ForEach-Object { "$($_.personId):$($_.faceCount)" }) -join '|')"
    $root = Get-Root
    if (@(Find-ButtonsByName $root $MergePeople).Count -ge 1 -and $null -eq (Test-TextPresent $root $SelectAtLeast2)) {
        $null = Invoke-ButtonByName $root $MergePeople
        Start-Sleep -Milliseconds 900
    }
    $mergeCbs = @(Get-CheckBoxes (Get-Root) | Sort-Object { $_.Current.BoundingRectangle.Y }, { $_.Current.BoundingRectangle.X })
    $note += "finalMergeCheckBoxes=$($mergeCbs.Count)"
    if ($mergeCbs.Count -lt 3) { throw "expected 3 merge checkboxes pre-merge, found $($mergeCbs.Count)" }
    # Card centers: find anchor texts to map checkbox indices.
    $root = Get-Root
    $anchorsPos = @{}
    foreach ($lbl in @($RenamedName, $newPersonLabel, 'Person 4')) {
        $els = @(Find-TextsExact $root $lbl)
        if ($els.Count -ge 1) { $anchorsPos[$lbl] = Element-Center $els[0] }
    }
    $note += "finalMergeAnchors=$(($anchorsPos.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value.X),$($_.Value.Y)" }) -join '|')"
    # For each card, the merge checkbox is the CheckBox nearest above/near its anchor.
    function Get-CheckBoxForAnchor($anchorLabel) {
        $r = Get-Root
        if (-not $anchorsPos.ContainsKey($anchorLabel)) { return $null }
        $a = $anchorsPos[$anchorLabel]
        $best = $null; $bestD = [double]::MaxValue
        foreach ($cb in @(Get-CheckBoxes $r)) {
            try {
                $c = Element-Center $cb
                $d = [Math]::Sqrt([Math]::Pow($c.X - $a.X, 2) + [Math]::Pow($c.Y - $a.Y, 2))
                if ($d -lt $bestD) { $bestD = $d; $best = $cb }
            } catch {}
        }
        return $best
    }
    $cbNew = Get-CheckBoxForAnchor $newPersonLabel
    $cbP1 = Get-CheckBoxForAnchor $RenamedName
    if ($null -eq $cbNew -or $null -eq $cbP1) { throw "could not locate merge checkboxes for new person / p000001" }
    $null = Toggle-CheckBoxEl $cbNew
    Start-Sleep -Milliseconds 800
    $cbP1 = Get-CheckBoxForAnchor $RenamedName
    $null = Toggle-CheckBoxEl $cbP1
    Start-Sleep -Milliseconds 900
    $m2txt = Test-TextPresent (Get-Root) "$MergeWord (2)"
    $note += "finalMergeSelected2=[$m2txt]"
    if ($null -eq $m2txt) { throw "final merge selection != 2 after checkbox toggles" }
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root "$MergeWord (2)")) { throw "final Merge button not invoked" }
    Start-Sleep -Milliseconds 800
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $ConfirmMerge)) { throw "Confirm merge button not invoked" }
    $mergeRes = Poll-Index $Copy1Dir $hubFileName 30 {
        param($idx)
        $idx.persons.Count -eq 2
    }
    $idxPost = $mergeRes.Index
    $postSummary = ''
    $group0Owner = '??'; $group2Owner = '??'
    if ($idxPost) {
        $postSummary = ($idxPost.persons | ForEach-Object { "$($_.personId):faces=$($_.faceCount)" }) -join '|'
        $f0 = @(Get-PersonFaces $idxPost 'p000001')
        foreach ($pr in $idxPost.videos.PSObject.Properties) {
            foreach ($f in @($pr.Value.faces)) {
                if ($f.groupId -eq 0) { $group0Owner = "$($f.personId)" }
                if ($f.groupId -eq 2) { $group2Owner = "$($f.personId)" }
            }
        }
    }
    $note += "finalMergePersisted=$($mergeRes.Ok) postPersons=$postSummary group0Owner=$group0Owner group2Owner=$group2Owner"
    if (-not $mergeRes.Ok) { throw "final merge did not persist (persons != 2)" }
    if ($group0Owner -ne $group2Owner) { throw "merged groups do not share one owner (g0=$group0Owner g2=$group2Owner)" }
    Save-FullScreenshot (Shot 'task10-12-merged.png')
    Log-Step 'final-merge' 'PASS' "persons=$postSummary mergedOwner=$group0Owner"

    # ---------- Settings: face enabled + showPersonsSidebar ----------
    $root = Get-Root
    if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "Settings nav not invoked" }
    Start-Sleep -Milliseconds 1500
    $faceHdr = Wait-Text (Get-Root) (JP @(0x9854,0x8A8D,0x8B58)) 15
    $note += "settingsFaceHeader=[$faceHdr]"
    if ($null -eq $faceHdr) { throw "Face recognition section not shown in Settings" }
    # Face enabled: read copy .vha2 state while running, toggle, poll.
    $hubNow = (Get-Content $hub1 -Raw | ConvertFrom-Json)
    $enabledBefore = $hubNow.faceSettings.enabled
    $note += "faceEnabledBefore=$enabledBefore"
    $cbFace = Find-CheckBoxByAria (Get-Root) 'face enabled'
    if ($null -eq $cbFace) { throw "face enabled checkbox not found" }
    $togF = Toggle-CheckBoxEl $cbFace
    $flipOk = Poll-FileCond 20 {
        $h = Get-Content $hub1 -Raw | ConvertFrom-Json
        [bool]$h.faceSettings.enabled -ne [bool]$enabledBefore
    }
    $hubNow = (Get-Content $hub1 -Raw | ConvertFrom-Json)
    $enabledMid = $hubNow.faceSettings.enabled
    $note += "faceToggle1=$togF flippedPersisted=$flipOk enabledMid=$enabledMid"
    if (-not $flipOk) { throw "face enabled toggle did not persist to copy .vha2 while running" }
    $finalEnabledOk = $false
    if ([bool]$enabledMid -eq $false) {
        $cbFace = Find-CheckBoxByAria (Get-Root) 'face enabled'
        $togF2 = Toggle-CheckBoxEl $cbFace
        $finalEnabledOk = Poll-FileCond 20 {
            $h = Get-Content $hub1 -Raw | ConvertFrom-Json
            $h.faceSettings.enabled -eq $true
        }
        $note += "faceToggle2=$togF2 finalEnabledTrue=$finalEnabledOk"
    } else { $finalEnabledOk = $true }
    if (-not $finalEnabledOk) { throw "face enabled did not end persisted=true in copy .vha2" }
    Log-Step 'settings-face-enabled' 'PASS' "before=$enabledBefore final=true persistedWhileRunning=true"
    # showPersonsSidebar off->on (settings COPY persisted).
    $sj0 = Get-Content $TestSettings -Raw | ConvertFrom-Json
    $spireBefore = $sj0.buttonSettings.showPersonsSidebar.toggled
    $note += "showPersonsSidebarBefore=$spireBefore (null means absent=default true)"
    $cbSidebar = Find-CheckBoxByAria (Get-Root) 'showPersonsSidebar'
    if ($null -eq $cbSidebar) { throw "showPersonsSidebar checkbox not found" }
    $togS = Toggle-CheckBoxEl $cbSidebar
    $offOk = Poll-FileCond 20 {
        $sj = Get-Content $TestSettings -Raw | ConvertFrom-Json
        $sj.buttonSettings.showPersonsSidebar.toggled -eq $false
    }
    $note += "sidebarToggleOff=$togS persistedFalse=$offOk"
    if (-not $offOk) { throw "showPersonsSidebar=false did not persist to settings copy" }
    Start-Sleep -Milliseconds 800
    $cbSidebar = Find-CheckBoxByAria (Get-Root) 'showPersonsSidebar'
    $togS2 = Toggle-CheckBoxEl $cbSidebar
    $onOk = Poll-FileCond 20 {
        $sj = Get-Content $TestSettings -Raw | ConvertFrom-Json
        $sj.buttonSettings.showPersonsSidebar.toggled -eq $true
    }
    $note += "sidebarToggleOn=$togS2 persistedTrue=$onOk"
    if (-not $onOk) { throw "showPersonsSidebar=true did not persist to settings copy" }
    [void][Win32T10]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 500
    Save-FullScreenshot (Shot 'task10-13-settings-face.png')
    Log-Step 'settings-show-persons-sidebar' 'PASS' "off->on persisted in settings copy"

    # ---------- Back Home, apply filter, hub-switch to copy 2 ----------
    $null = Invoke-ButtonByName (Get-Root) $BtnPersons
    Start-Sleep -Milliseconds 900
    $root = Get-Root
    if (@(Find-ButtonsByName $root $BackHome).Count -ge 1) {
        $null = Invoke-ButtonByName $root $BackHome
        Start-Sleep -Milliseconds 1000
    }
    $gridHome = Wait-Text (Get-Root) $NeedleGrid1 15
    $note += "homeAfterSettingsGrid=[$gridHome]"
    if ($null -eq $gridHome) { throw "did not return Home after Settings" }
    # Sidebar should show 2 persons again (copy1 post-merge names:
    # renamed p000001 + Person 4).
    $sideRenamed = Wait-Text (Get-Root) $RenamedName 15
    $note += "sidebarAfterSettingsToggle renamed=[$sideRenamed]"
    # Apply a filter so the hub-switch stale-filter assert is real.
    $root = Get-Root
    $sideEls = @(Find-TextsExact $root $RenamedName)
    if ($sideEls.Count -ge 1) {
        $ci = Click-ElementCenter $sideEls[0]
        $chip2 = Wait-Button (Get-Root) $ChipPrefix 10
        $note += "preSwitchFilterClick=$ci chipVisible=$chip2"
    } else { $note += "preSwitchFilterClick=sidebar-renamed-not-found" }
    $hub2 = $prep2.HubPath
    $dlg2 = Open-HubViaDialog $proc $hub2
    $grid2 = Wait-Text (Get-Root) $NeedleGrid1 20
    $note += "hubSwitchGrid=[$grid2] dialogs=$dlg2"
    if ($null -eq $grid2) { throw "grid after hub switch to copy2 not found" }
    $null = Invoke-ButtonByName (Get-Root) $BtnPersons
    Start-Sleep -Milliseconds 900
    $root = Get-Root
    if (@(Find-ButtonsByName $root $BackHome).Count -ge 1) {
        $null = Invoke-ButtonByName $root $BackHome
        Start-Sleep -Milliseconds 1000
    }
    $grid2b = Wait-Text (Get-Root) $NeedleGrid1 15
    $cp1 = Wait-Text (Get-Root) 'Person 1' 20
    $cp4 = Wait-Text (Get-Root) 'Person 4' 20
    $root = Get-Root
    $staleRenamed = Test-TextPresent $root $RenamedName
    $chipAfter = @(Find-ButtonsByName $root $ChipPrefix).Count
    $note += "afterSwitch grid=[$grid2b] Person1=[$cp1] Person4=[$cp4] staleRenamed=[$staleRenamed] chipButtons=$chipAfter"
    if ($null -eq $grid2b -or $null -eq $cp1 -or $null -eq $cp4) { throw "copy2 sidebar/grid not as expected after hub switch" }
    if ($null -ne $staleRenamed) { throw "STALE renamed person visible after hub switch to copy2" }
    if ($chipAfter -gt 0) { throw "STALE person filter chip visible after hub switch" }
    [void][Win32T10]::SetForegroundWindow($script:Hwnd)
    Start-Sleep -Milliseconds 600
    Save-FullScreenshot (Shot 'task10-14-hub-switch-copy2.png')
    Log-Step 'hub-switch-no-stale' 'PASS' "copy2 Person1/Person4 shown, renamed absent, chip absent"

    $corePass = $true

    # ---------- OPTIONAL: light-pack download + Scan now on scan copy ----------
    try {
        $optNotes = @()
        $root = Get-Root
        if (-not (Invoke-ButtonByName $root $BtnSettings)) { throw "optional: Settings nav not invoked" }
        Start-Sleep -Milliseconds 1500
        $selPack = Select-ComboOptionByKeyboard 'face model pack' 'light' 1 {
            try {
                $hh = Get-Content $hub2 -Raw | ConvertFrom-Json
                "$($hh.faceSettings.modelPack)" -eq 'light'
            } catch { $false }
        }
        $optNotes += "packSelect=$selPack"
        $packOk = Poll-FileCond 20 {
            $h = Get-Content $hub2 -Raw | ConvertFrom-Json
            "$($h.faceSettings.modelPack)" -eq 'light'
        }
        $optNotes += "copy2ModelPackLightPersisted=$packOk"
        Start-Sleep -Milliseconds 1200
        $dlDeadlineSec = 600
        $preFiles = (Test-Path (Join-Path $ModelsRoot 'light\det_500m.onnx')) -and
                    (Test-Path (Join-Path $ModelsRoot 'light\w600k_mbf.onnx'))
        if ($preFiles) {
            # Downloaded by an earlier run of this script: the UI
            # correctly hides the download button when ready.
            $dlOk = $true
            $optNotes += 'lightFilesAlreadyPresent=true downloadSkipped=already-downloaded'
        } else {
            $dlPresent = @(Find-ButtonsByName (Get-Root) (JP @(0x30E2,0x30C7,0x30EB,0x3092,0x30C0,0x30A6,0x30F3,0x30ED,0x30FC,0x30C9))).Count
            $optNotes += "downloadButtonPresent=$dlPresent"
            if ($dlPresent -lt 1) { throw "optional: Download models button not present (status known?)" }
            $root = Get-Root
            if (-not (Invoke-ButtonByName $root (JP @(0x30E2,0x30C7,0x30EB,0x3092,0x30C0,0x30A6,0x30F3,0x30ED,0x30FC,0x30C9)))) { throw "optional: Download button not invoked" }
            $dlOk = Poll-FileCond $dlDeadlineSec {
                (Test-Path (Join-Path $ModelsRoot 'light\det_500m.onnx')) -and
                (Test-Path (Join-Path $ModelsRoot 'light\w600k_mbf.onnx'))
            }
        }
        $completeTxt = $null
        try { $completeTxt = Test-TextPresent (Get-Root) (JP @(0x30C0,0x30A6,0x30F3,0x30ED,0x30FC,0x30C9,0x5B8C,0x4E86,0x3002)) } catch {}
        $errTxt = $null
        try { $errTxt = Test-TextPresent (Get-Root) ([char]0x2717) } catch {}
        $optNotes += "downloadFilesPresent=$dlOk completeText=[$completeTxt] errMark=[$errTxt]"
        Save-FullScreenshot (Shot 'task10-15-optional-download.png')
        if (-not $dlOk) { throw "optional: light pack files did not arrive within ${dlDeadlineSec}s" }
        Log-Step 'optional-download-light' 'PASS' ($optNotes -join '; ')
        # Separate fresh scan copy: faces/ removed from the COPY only
        # (fresh scan setup), pack=light, enabled=true.
        $scanPrep = Prepare-Copy $ScanCopyDir 'light' $true $false
        $note += "scanCopyHub=$($scanPrep.HubPath)"
        if ((Test-Path (Join-Path $ScanCopyDir 'vha-gerrardon\faces'))) { throw "optional: scan copy faces dir still present" }
        $dlg3 = Open-HubViaDialog $proc $scanPrep.HubPath
        $optNotes += "scanCopyOpenDialogs=$dlg3"
        $null = Invoke-ButtonByName (Get-Root) $BtnSettings
        Start-Sleep -Milliseconds 1500
        $readyTxt = Wait-Text (Get-Root) (JP @(0x30E2,0x30C7,0x30EB,0x30D5,0x30A1,0x30A4,0x30EB,0x304C,0x898B,0x3064,0x304B,0x308A,0x307E,0x3057,0x305F,0x3A)) 20
        $optNotes += "scanCopyModelReadyText=[$readyTxt]"
        $scanEnabled = $false
        $scanDeadline = (Get-Date).AddSeconds(20)
        while ((Get-Date) -lt $scanDeadline) {
            if (Test-ButtonEnabled (Get-Root) (JP @(0x4ECA,0x3059,0x3050,0x9854,0x3092,0x30B9,0x30AD,0x30E3,0x30F3))) { $scanEnabled = $true; break }
            Start-Sleep -Milliseconds 600
        }
        $optNotes += "scanNowEnabled=$scanEnabled"
        if (-not $scanEnabled) { throw "optional: Scan faces now not enabled on scan copy" }
        $root = Get-Root
        if (-not (Invoke-ButtonByName $root (JP @(0x4ECA,0x3059,0x3050,0x9854,0x3092,0x30B9,0x30AD,0x30E3,0x30F3)))) { throw "optional: Scan faces now not invoked" }
        $scanIdx = Join-Path $ScanCopyDir 'vha-gerrardon\faces\index.json'
        $scanOk = Poll-FileCond 600 {
            if (-not (Test-Path $scanIdx)) { return $false }
            try {
                $j = Get-Content $scanIdx -Raw | ConvertFrom-Json
                foreach ($vprop in $j.videos.PSObject.Properties) {
                    if (@($vprop.Value.faces).Count -gt 0) { return $true }
                }
                return $false
            } catch { return $false }
        }
        $scanSummary = 'none'
        if ($scanOk) {
            $sj2 = Get-Content $scanIdx -Raw | ConvertFrom-Json
            $tot = 0
            foreach ($vprop in $sj2.videos.PSObject.Properties) { $tot += @($vprop.Value.faces).Count }
            $scanSummary = "modelId=$($sj2.modelId) persons=$(@($sj2.persons).Count) faces=$tot"
        }
        $optNotes += "scanIndexWithFaces=$scanOk $scanSummary"
        Save-FullScreenshot (Shot 'task10-16-optional-scan.png')
        if (-not $scanOk) { throw "optional: scan produced no faces within 600s" }
        $optionalResult = "PASS $($optNotes -join '; ')"
        Log-Step 'optional-scan' 'PASS' ($optNotes -join '; ')
    } catch {
        $optionalResult = "FAIL $_"
        Log-Step 'optional-step' 'FAIL-recorded' "$_"
        try { Save-FullScreenshot (Shot 'task10-97-optional-failure.png') } catch {}
    }

    # ---------- Clean X exit ----------
    $clickInfo = Click-CloseX $script:Hwnd
    $note += "close: $clickInfo"
    $exited = Wait-Exited $proc 20
    $note += "exitedAfterCleanClose=$exited exitCode=$(try{$proc.ExitCode}catch{'+'})"
    if (-not $exited) { throw "process did not exit after clean close" }
    $proc = $null
    Log-Step 'clean-close' 'PASS' "exited=true"

    $pass = $corePass
} catch {
    try { Save-FullScreenshot (Shot 'task10-99-failure.png') } catch {}
    try { $null = Dump-UIA 'failure' } catch {}
    $note += "EXCEPTION: $_"
    Log-Step 'journey-exception' 'FAIL' "$_"
    $pass = $false
    $corePass = $false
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

# ---------- Originals guard (after) ----------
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
    journey = 'task10-persons'
    pass = $pass
    corePass = $corePass
    task4 = ($task4Results -join '; ')
    optional = $optionalResult
    guardOk = $guardOk
    notes = ($note -join '; ')
}
$line = $entry | ConvertTo-Json -Compress
Add-Content -Path $ResultsJsonl -Value $line -Encoding UTF8
Write-Output $line
Write-Output "SUMMARY pass=$pass corePass=$corePass guardOk=$guardOk optional=$optionalResult"
if ($pass) { exit 0 } else { exit 1 }
