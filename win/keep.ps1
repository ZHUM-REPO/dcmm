# Opens the first VPK below a folder as soon as there is one, and keeps it open for a while, as another program would.
param([string]$In, [string]$Share = "Read", [double]$Seconds = 60, [string]$Until = "?")
$s = $null; $end = (Get-Date).AddSeconds(150); "ready"
while (-not $s -and (Get-Date) -lt $end) {
  if ([IO.Directory]::Exists($In)) { foreach ($f in [IO.Directory]::EnumerateFiles($In, "*.vpk", "AllDirectories")) { try { $s = [IO.File]::Open($f, "Open", "Read", $Share); "open: $f"; break } catch { } } }
  if (-not $s) { [Threading.Thread]::Sleep(3) }
}
$stop = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $stop -and -not [IO.File]::Exists($Until)) { [Threading.Thread]::Sleep(20) }
if ($s) { $s.Dispose() }; "let go"
