#Requires -Version 7
<#
.SYNOPSIS
  Smoke test of the Windows build on a real desktop (used by CI).

.DESCRIPTION
  Starts the viewer the way a terminal does and checks that the command
  returns at once while the window stays; runs the viewer's self-test
  (render, screenshot, theme key, live reload) for each theme; exports PDF
  and HTML with mdv-pdf. Results, screenshots and PDFs go to -Out.

.EXAMPLE
  pwsh ci/smoke-test.ps1 -Bin target\release -Out $env:TEMP\mdv-smoke
#>
param(
    [string]$Bin = 'target\release',
    [string]$Out = (Join-Path ([IO.Path]::GetTempPath()) 'mdv-smoke')
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = Split-Path -Parent $PSScriptRoot
$mdv = (Resolve-Path (Join-Path $Bin 'mdv.exe')).Path
$pdf = (Resolve-Path (Join-Path $Bin 'mdv-pdf.exe')).Path
Remove-Item -Recurse -Force $Out -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $Out | Out-Null
# The self-test edits its document: work on copies.
$docs = Join-Path $Out 'docs'
Copy-Item -Recurse (Join-Path $root 'tests\fixtures') $docs

$summary = [Collections.Generic.List[string]]::new()
$failures = [Collections.Generic.List[string]]::new()
function Note([string]$text) { Write-Host "OK    $text"; $summary.Add($text) }
function Fail([string]$text) { Write-Host "FAIL  $text"; $failures.Add($text); $summary.Add("FAIL: $text") }
function Escape([string]$text) { $text -replace '%', '%25' -replace "`r", '%0D' -replace "`n", '%0A' }

# Run a program the way a script or editor would: output captured through
# pipes, waiting for it to exit. Also reports whether the pipes were closed,
# which they are not if a process left behind still holds them.
function Invoke-Exe([string]$exe, [string[]]$arguments, [int]$timeoutMs = 120000) {
    $psi = [Diagnostics.ProcessStartInfo]::new($exe)
    foreach ($a in $arguments) { $psi.ArgumentList.Add($a) }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($psi)
    $stdout = $p.StandardOutput.ReadToEndAsync()
    $stderr = $p.StandardError.ReadToEndAsync()
    $exited = $p.WaitForExit($timeoutMs)
    $ms = $sw.ElapsedMilliseconds
    if (-not $exited) { $p.Kill($true) }
    $closed = [Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($stdout, $stderr), 10000)
    [pscustomobject]@{
        Exited      = $exited
        Code        = if ($exited) { $p.ExitCode } else { -1 }
        Ms          = $ms
        PipesClosed = $closed
        Out         = if ($stdout.IsCompleted) { $stdout.Result } else { '' }
        Err         = if ($stderr.IsCompleted) { $stderr.Result } else { '' }
    }
}

function Get-Windows([int[]]$exclude) {
    @(Get-Process mdv -ErrorAction SilentlyContinue |
        Where-Object { $exclude -notcontains $_.Id -and $_.MainWindowTitle })
}

$mb = { param($f) '{0:N2} MB' -f ((Get-Item $f).Length / 1MB) }
Note ("binaries: mdv.exe {0}, mdv-pdf.exe {1}" -f (& $mb $mdv), (& $mb $pdf))

# ---------------------------------------------------------------- command line
$r = Invoke-Exe $mdv @('--version')
if ($r.Code -eq 0 -and $r.Out -match '^mdv \d+\.\d+\.\d+') { Note "mdv --version: $($r.Out.Trim())" }
else { Fail "mdv --version: exit $($r.Code), output '$($r.Out)$($r.Err)'" }

$r = Invoke-Exe $mdv @('--help')
if ($r.Code -eq 0 -and $r.Out -match 'Usage: mdv') { Note 'mdv --help prints the usage' }
else { Fail "mdv --help: exit $($r.Code), output '$($r.Out)$($r.Err)'" }

$r = Invoke-Exe $mdv @('no-such-file.md')
if ($r.Code -eq 1 -and $r.Err -match 'no such file') { Note "missing file: $($r.Err.Trim())" }
else { Fail "missing file: exit $($r.Code), stderr '$($r.Err)'" }

$r = Invoke-Exe $mdv @('--bogus')
if ($r.Code -eq 2 -and $r.Err -match 'unknown option') { Note 'unknown options are reported' }
else { Fail "unknown option: exit $($r.Code), stderr '$($r.Err)'" }

$r = Invoke-Exe $pdf @('--version')
if ($r.Code -eq 0 -and $r.Out -match '^mdv-pdf \d') { Note "mdv-pdf --version: $($r.Out.Trim())" }
else { Fail "mdv-pdf --version: exit $($r.Code), output '$($r.Out)$($r.Err)'" }

# ------------------------------------------------------------------ self-tests
# The first run also creates the WebView2 profile (a cold start).
$runs = @(
    @{ Name = 'blue'; Theme = 'blue'; Doc = 'sample.md' },
    @{ Name = 'light'; Theme = 'light'; Doc = 'sample.md' },
    @{ Name = 'dark'; Theme = 'dark'; Doc = 'sample.md' },
    @{ Name = 'folder'; Theme = 'auto'; Doc = 'sub' },
    @{ Name = 'links'; Theme = 'dark'; Doc = 'links.md' }
)
foreach ($run in $runs) {
    $dir = Join-Path $Out "selftest-$($run.Name)"
    $doc = Join-Path $docs $run.Doc
    $r = Invoke-Exe $mdv @('--self-test', $dir, '--theme', $run.Theme, '--', $doc)
    $file = Join-Path $dir 'result.txt'
    $text = if (Test-Path $file) { (Get-Content -Raw $file).Trim() } else { '(no result.txt)' }
    Write-Host "--- self-test $($run.Name): exit $($r.Code) after $($r.Ms) ms`n$text"
    $t = @{}
    foreach ($line in $text -split "`r?`n") {
        if ($line -match '^(\w+)=(.*)$') { $t[$Matches[1]] = $Matches[2] }
    }
    if ($r.Code -eq 0 -and $t['result'] -eq 'ok') {
        Note ('self-test {0}: window {1} ms, web view {2} ms, page ready {3} ms; live reload {4} ms after the edit; theme after "t": {5}' -f
            $run.Name, $t['window_shown_ms'], $t['webview_created_ms'], $t['page_ready_ms'],
            ([int]$t['reloaded_ms'] - [int]$t['edited_at_ms']), $t['theme_after_t'])
    } else {
        Fail "self-test $($run.Name): exit $($r.Code): $($text -replace "`r?`n", ' | ')"
    }
}
if (Get-Process mdv -ErrorAction SilentlyContinue) { Fail 'a self-test window was left open' }

# ------------------------------------------------- started like from a terminal
$before = @(Get-Process mdv -ErrorAction SilentlyContinue | ForEach-Object Id)
$sw = [Diagnostics.Stopwatch]::StartNew()
$r = Invoke-Exe $mdv @((Join-Path $docs 'sample.md'), (Join-Path $docs 'links.md')) 15000
if (-not $r.Exited) { Fail "mdv did not return to the terminal within 15 s" }
elseif ($r.Code -ne 0) { Fail "mdv returned exit code $($r.Code): $($r.Err)" }
elseif (-not $r.PipesClosed) { Fail "mdv returned, but the windows keep the terminal's output pipes open" }
else { Note "mdv a.md b.md returned to the terminal after $($r.Ms) ms (pipes closed)" }

$windows = @()
while ($windows.Count -lt 2 -and $sw.ElapsedMilliseconds -lt 30000) {
    Start-Sleep -Milliseconds 25
    $windows = Get-Windows $before
}
if ($windows.Count -eq 2) {
    Note ("two windows ({0}) shown {1} ms after the command" -f
        (($windows | ForEach-Object { "'$($_.MainWindowTitle)'" }) -join ', '), $sw.ElapsedMilliseconds)
} else {
    Fail "expected 2 windows, found $($windows.Count) after 30 s"
}
Start-Sleep -Seconds 2
foreach ($w in $windows) {
    $null = $w.CloseMainWindow()
    if (-not $w.WaitForExit(10000)) { $w.Kill(); Fail "window '$($w.MainWindowTitle)' ignored WM_CLOSE" }
}
$state = Join-Path $env:LOCALAPPDATA 'mdv\state.txt'
if (Test-Path $state) { Note "closing saved the window state: $((Get-Content $state) -join ', ')" }
else { Fail 'closing the window did not save its state' }

# ---------------------------------------------- screenshots of the real window
# Whole windows (title bar included) as a user sees them, one per theme.
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class MdvWindow {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("dwmapi.dll")]
    public static extern int DwmGetWindowAttribute(IntPtr hwnd, int attribute, out RECT rect, int size);
    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hwnd);
}
'@
$showcase = Join-Path $Out 'showcase.md'
Copy-Item (Join-Path $root 'docs\showcase.md') $showcase
foreach ($theme in 'blue', 'light', 'dark') {
    $before = @(Get-Process mdv -ErrorAction SilentlyContinue | ForEach-Object Id)
    $null = Invoke-Exe $mdv @('--theme', $theme, $showcase) 15000
    $sw = [Diagnostics.Stopwatch]::StartNew()
    $win = $null
    while (-not $win -and $sw.ElapsedMilliseconds -lt 30000) {
        Start-Sleep -Milliseconds 50
        $win = Get-Windows $before | Select-Object -First 1
    }
    if (-not $win) { Fail "window screenshot ($theme): no window appeared"; continue }
    Start-Sleep -Seconds 2 # let the page render
    try {
        $null = [MdvWindow]::SetForegroundWindow($win.MainWindowHandle)
        Start-Sleep -Milliseconds 300
        $rect = [MdvWindow+RECT]::new()
        # DWMWA_EXTENDED_FRAME_BOUNDS: the visible frame, without the shadow.
        $null = [MdvWindow]::DwmGetWindowAttribute($win.MainWindowHandle, 9, [ref]$rect, 16)
        $size = [Drawing.Size]::new($rect.Right - $rect.Left, $rect.Bottom - $rect.Top)
        $bitmap = [Drawing.Bitmap]::new($size.Width, $size.Height)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $size)
        $bitmap.Save((Join-Path $Out "window-$theme.png"), [Drawing.Imaging.ImageFormat]::Png)
        $graphics.Dispose()
        $bitmap.Dispose()
        Note "window screenshot ($theme): $($size.Width)x$($size.Height)"
    } catch {
        Write-Host "::warning::window screenshot ($theme) failed: $_"
    }
    $null = $win.CloseMainWindow()
    if (-not $win.WaitForExit(10000)) { $win.Kill(); Fail "window ($theme) ignored WM_CLOSE" }
}

# ------------------------------------------------------------------ PDF / HTML
$pdfDir = Join-Path $Out 'pdf'
New-Item -ItemType Directory -Force $pdfDir | Out-Null
$sample = Join-Path $docs 'sample.md'
$cases = @(
    @{ Name = 'sample-a4'; Args = @($sample) },
    @{ Name = 'sample-b5-landscape-dark'; Args = @($sample, '-t', 'dark', '-p', 'B5', '-l') },
    @{ Name = 'sample-letter-blue'; Args = @($sample, '-t', 'blue', '-p', 'letter', '-m', '0.5in', '--no-page-numbers') },
    @{ Name = 'links'; Args = @((Join-Path $docs 'links.md'), '-s', '90%') }
)
foreach ($c in $cases) {
    $file = Join-Path $pdfDir "$($c.Name).pdf"
    $r = Invoke-Exe $pdf ($c.Args + @('-o', $file)) 180000
    if ($r.Code -ne 0 -or -not (Test-Path $file)) {
        Fail "mdv-pdf $($c.Name): exit $($r.Code): $($r.Out)$($r.Err)"
        continue
    }
    $bytes = [IO.File]::ReadAllBytes($file)
    $text = [Text.Encoding]::Latin1.GetString($bytes)
    $pages = [regex]::Matches($text, '/Type\s*/Page[^s]').Count
    $facts = '{0} pages, {1:N0} KB, outline {2}, tagged {3}, {4} ms' -f $pages, ($bytes.Length / 1KB),
        $text.Contains('/Outlines'), $text.Contains('/StructTreeRoot'), $r.Ms
    if (-not $text.StartsWith('%PDF-') -or $bytes.Length -lt 4KB) { Fail "mdv-pdf $($c.Name): not a PDF ($facts)" }
    else { Note "mdv-pdf $($c.Name): $facts; $($r.Out.Trim())" }
}

$folder = Join-Path $pdfDir 'batch'
$r = Invoke-Exe $pdf @($sample, (Join-Path $docs 'links.md'), (Join-Path $docs 'sub'), '-o', $folder) 300000
$made = @(Get-ChildItem $folder -Filter *.pdf -ErrorAction SilentlyContinue)
if ($r.Code -eq 0 -and $made.Count -eq 3) {
    Note ("mdv-pdf with 3 inputs: {0} in {1} ms" -f (($made | ForEach-Object Name) -join ', '), $r.Ms)
} else {
    Fail "mdv-pdf with 3 inputs: exit $($r.Code), made $($made.Count): $($r.Out)$($r.Err)"
}

$html = Join-Path $Out 'sample.html'
$r = Invoke-Exe $pdf @('--html', $sample, '-o', $html)
if ($r.Code -eq 0 -and (Test-Path $html)) {
    $page = Get-Content -Raw $html
    $embedded = $page.Contains('data:image/svg+xml;base64,')
    if ($embedded) { Note ("HTML export: {0:N0} KB, images embedded, {1} ms" -f ((Get-Item $html).Length / 1KB), $r.Ms) }
    else { Fail 'HTML export: the local image was not embedded' }
} else {
    Fail "HTML export: exit $($r.Code): $($r.Out)$($r.Err)"
}

# --------------------------------------------------------------------- report
$summary | Set-Content -Encoding utf8 (Join-Path $Out 'summary.txt')
if ($env:GITHUB_STEP_SUMMARY) {
    @('### Smoke test', '') + ($summary | ForEach-Object { "- $_" }) |
        Add-Content -Encoding utf8 $env:GITHUB_STEP_SUMMARY
}
if ($env:GITHUB_ACTIONS) {
    Write-Host "::notice title=Smoke test::$(Escape ($summary -join "`n"))"
    foreach ($f in $failures | Select-Object -First 9) { Write-Host "::error title=Smoke test::$(Escape $f)" }
}
if ($failures.Count -gt 0) {
    Write-Host "$($failures.Count) check(s) failed"
    exit 1
}
Write-Host 'All checks passed'
