# Task 1 (desktop UI redesign): token contrast gate.
# Parses apps/vha-desktop/assets/app.css for `--name: #rrggbb;` declarations
# inside the `:root` (light) and `[data-theme="dark"]` blocks, computes WCAG
# contrast ratios and asserts AA (4.5:1) for the core text/background pairs
# in both themes. Exits 1 if any pair fails or a token is missing.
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
function Get-TokensForSelector([string]$Selector) {
    $tokens = @{}
    $pattern = [regex]::Escape($Selector) + '\s*\{([^}]*)\}'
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

$RootTokens = Get-TokensForSelector ':root'
$DarkTokens = @{}
foreach ($key in $RootTokens.Keys) { $DarkTokens[$key] = $RootTokens[$key] }
$DarkOverrides = Get-TokensForSelector '[data-theme="dark"]'
foreach ($key in $DarkOverrides.Keys) { $DarkTokens[$key] = $DarkOverrides[$key] }

$Pairs = @(
    @{ Name = 'text/bg';            Fg = 'text';       Bg = 'bg' },
    @{ Name = 'text/surface';       Fg = 'text';       Bg = 'surface' },
    @{ Name = 'text-muted/surface'; Fg = 'text-muted'; Bg = 'surface' },
    @{ Name = 'text-faint/surface'; Fg = 'text-faint'; Bg = 'surface' },
    @{ Name = 'on-accent/accent';   Fg = 'on-accent';  Bg = 'accent' },
    @{ Name = 'danger/danger-weak'; Fg = 'danger';     Bg = 'danger-weak' }
)

$Themes = @(
    @{ Name = 'light'; Tokens = $RootTokens },
    @{ Name = 'dark';  Tokens = $DarkTokens }
)

$MinRatio = 4.5
$AnyFail = $false

Write-Host ('{0,-22} {1,7}  {2,-5}  {3}' -f 'pair', 'ratio', 'theme', 'result')
Write-Host ('{0,-22} {1,7}  {2,-5}  {3}' -f ('-' * 22), ('-' * 7), ('-' * 5), ('-' * 6))

foreach ($theme in $Themes) {
    foreach ($pair in $Pairs) {
        $fg = $theme.Tokens[$pair.Fg]
        $bg = $theme.Tokens[$pair.Bg]
        if (-not $fg -or -not $bg) {
            $missing = @()
            if (-not $fg) { $missing += "--$($pair.Fg)" }
            if (-not $bg) { $missing += "--$($pair.Bg)" }
            Write-Host ('{0,-22} {1,7}  {2,-5}  {3}' -f $pair.Name, 'n/a', $theme.Name, ('FAIL (missing ' + ($missing -join ', ') + ')'))
            $AnyFail = $true
            continue
        }
        $ratio = Get-Contrast $fg $bg
        $ok = $ratio -ge $MinRatio
        if (-not $ok) { $AnyFail = $true }
        $result = if ($ok) { 'PASS' } else { 'FAIL' }
        Write-Host ('{0,-22} {1,7:N2}  {2,-5}  {3}' -f $pair.Name, $ratio, $theme.Name, $result)
    }
}

if ($AnyFail) {
    Write-Host "FAIL - one or more token pairs are below $MinRatio`:1 (WCAG AA)."
    exit 1
}

Write-Host "PASS - all token pairs meet $MinRatio`:1 (WCAG AA) in both themes."
exit 0
