# Task 1 (desktop UI redesign): token contrast gate.
# Parses apps/vha-desktop/assets/app.css for `--name: #rrggbb;` declarations
# inside the `:root` (light) and `[data-theme="dark"]` blocks, computes WCAG
# contrast ratios and asserts AA for the gated pairs in both themes:
#   - text and semantic colors at 4.5:1 (WCAG AA text)
#   - control boundaries at 3:1 (WCAG AA non-text UI components)
# It also asserts every color token declared on `:root` has an explicit dark
# override, so a dark theme can never silently inherit a light value.
# Exits 1 if any pair fails, a token is missing, or an override is missing.
# Usage: pwsh -File apps/vha-desktop/gate-regression/check-token-contrast.ps1
$ErrorActionPreference = 'Stop'

$AppDir  = Split-Path $PSScriptRoot -Parent
$CssPath = Join-Path $AppDir 'assets\app.css'

if (-not (Test-Path -LiteralPath $CssPath)) {
    Write-Host "FAIL - app.css not found: $CssPath"
    exit 1
}

$Css = Get-Content -LiteralPath $CssPath -Raw

# Collect every color token declared in every block matching the selector.
# The selector argument is a regex fragment: `:root` is escaped, and the dark
# block matches its whole selector list (the attribute selector plus the
# html:has() arm that carries the tokens up to html/body).
function Get-TokensForSelector([string]$SelectorPattern) {
    $tokens = @{}
    $pattern = $SelectorPattern + '\s*\{([^}]*)\}'
    foreach ($block in [regex]::Matches($Css, $pattern)) {
        foreach ($m in [regex]::Matches($block.Groups[1].Value, '--([A-Za-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{6})\s*;')) {
            $tokens[$m.Groups[1].Value] = $m.Groups[2].Value.ToLowerInvariant()
        }
    }
    return $tokens
}

function Get-Channel([double]$c) {
    if ($c -le 0.03928) { return $c / 12.92 }
    return [Math]::Pow(($c + 0.055) / 1.055, 2.4)
}

function Get-Luminance([string]$Hex) {
    $r = Get-Channel ([Convert]::ToInt32($Hex.Substring(1, 2), 16) / 255.0)
    $g = Get-Channel ([Convert]::ToInt32($Hex.Substring(3, 2), 16) / 255.0)
    $b = Get-Channel ([Convert]::ToInt32($Hex.Substring(5, 2), 16) / 255.0)
    return 0.2126 * $r + 0.7152 * $g + 0.0722 * $b
}

function Get-Contrast([string]$Foreground, [string]$Background) {
    $lf = Get-Luminance $Foreground
    $lb = Get-Luminance $Background
    $hi = [Math]::Max($lf, $lb)
    $lo = [Math]::Min($lf, $lb)
    return ($hi + 0.05) / ($lo + 0.05)
}

$RootTokens = Get-TokensForSelector ([regex]::Escape(':root'))
$DarkTokens = @{}
foreach ($key in $RootTokens.Keys) { $DarkTokens[$key] = $RootTokens[$key] }
$DarkOverrides = Get-TokensForSelector '\[data-theme="dark"\](?:,\s*html:has\(\[data-theme="dark"\]\))?'
foreach ($key in $DarkOverrides.Keys) { $DarkTokens[$key] = $DarkOverrides[$key] }

# Each pair carries its own threshold: text/semantic colors are 4.5:1 (WCAG AA),
# control boundaries are 3:1 (WCAG AA for non-text UI components).
$Pairs = @(
    # text and semantic colors - 4.5:1
    @{ Name = 'text/bg';               Fg = 'text';           Bg = 'bg';           Min = 4.5 },
    @{ Name = 'text/surface';          Fg = 'text';           Bg = 'surface';      Min = 4.5 },
    @{ Name = 'text-muted/surface';    Fg = 'text-muted';     Bg = 'surface';      Min = 4.5 },
    @{ Name = 'text-faint/surface';    Fg = 'text-faint';     Bg = 'surface';      Min = 4.5 },
    @{ Name = 'text-faint/bg';         Fg = 'text-faint';     Bg = 'bg';           Min = 4.5 },
    @{ Name = 'on-accent/accent';      Fg = 'on-accent';      Bg = 'accent';       Min = 4.5 },
    @{ Name = 'danger/danger-weak';    Fg = 'danger';         Bg = 'danger-weak';  Min = 4.5 },
    @{ Name = 'favorite/surface';      Fg = 'favorite';       Bg = 'surface';      Min = 4.5 },
    @{ Name = 'star/surface';          Fg = 'star';           Bg = 'surface';      Min = 4.5 },
    # control boundaries - 3:1
    @{ Name = 'border-control/surface'; Fg = 'border-control'; Bg = 'surface';     Min = 3.0 },
    @{ Name = 'border-control/bg';      Fg = 'border-control'; Bg = 'bg';          Min = 3.0 }
)

$Themes = @(
    @{ Name = 'light'; Tokens = $RootTokens },
    @{ Name = 'dark';  Tokens = $DarkTokens }
)

$AnyFail = $false

Write-Host ('{0,-26} {1,7} {2,5}  {3,-5}  {4}' -f 'pair', 'ratio', 'min', 'theme', 'result')
Write-Host ('{0,-26} {1,7} {2,5}  {3,-5}  {4}' -f ('-' * 26), ('-' * 7), ('-' * 5), ('-' * 5), ('-' * 6))

foreach ($theme in $Themes) {
    foreach ($pair in $Pairs) {
        $fg = $theme.Tokens[$pair.Fg]
        $bg = $theme.Tokens[$pair.Bg]
        if (-not $fg -or -not $bg) {
            $missing = @()
            if (-not $fg) { $missing += "--$($pair.Fg)" }
            if (-not $bg) { $missing += "--$($pair.Bg)" }
            Write-Host ('{0,-26} {1,7} {2,5}  {3,-5}  {4}' -f $pair.Name, 'n/a', $pair.Min, $theme.Name, ('FAIL (missing ' + ($missing -join ', ') + ')'))
            $AnyFail = $true
            continue
        }
        $ratio = Get-Contrast $fg $bg
        $ok = $ratio -ge $pair.Min
        if (-not $ok) { $AnyFail = $true }
        $result = if ($ok) { 'PASS' } else { 'FAIL' }
        Write-Host ('{0,-26} {1,7:N2} {2,5}  {3,-5}  {4}' -f $pair.Name, $ratio, $pair.Min, $theme.Name, $result)
    }
}

# Every color token on :root must have an explicit dark override. --media-bg is
# theme-independent (video/photo letterbox) and is the documented allowlist.
$ThemeIndependent = @('media-bg')
foreach ($key in ($RootTokens.Keys | Sort-Object)) {
    if ($ThemeIndependent -contains $key) { continue }
    if (-not $DarkOverrides.ContainsKey($key)) {
        Write-Host ('{0,-26} {1,7} {2,5}  {3,-5}  {4}' -f "--$key", 'n/a', '-', 'dark', 'FAIL (missing dark override)')
        $AnyFail = $true
    }
}

if ($AnyFail) {
    Write-Host "FAIL - a token pair is below its threshold or a dark override is missing (WCAG AA)."
    exit 1
}

Write-Host "PASS - all token pairs meet their thresholds and every color token has a dark override."
exit 0
