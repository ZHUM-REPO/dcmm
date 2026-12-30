param([int]$Id)
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public class W { public delegate bool P(IntPtr h, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(P p, IntPtr l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
[DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr h);
[DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);
public static List<string> Of(int id) { var r = new List<string>(); EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == id) { var t = new StringBuilder(200); var c = new StringBuilder(200); GetWindowText(h, t, 200); GetClassName(h, c, 200); if (IsWindowVisible(h) || t.Length > 0) r.Add(String.Format("{0} [{1}]{2}{3}{4}{5}", c, t, IsWindowVisible(h) ? "" : " hidden", IsWindowEnabled(h) ? "" : " DISABLED", IsHungAppWindow(h) ? " HUNG" : "", GetWindow(h, 4) != IntPtr.Zero ? " owned" : "")); } return true; }, IntPtr.Zero); return r; } }
"@
$edge = (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue).pv
$new = @(Get-Process | Where-Object { $_.Name -match 'edgeupdate|setup|install|WerFault|msedgewebview2' } | Group-Object Name | ForEach-Object { "$($_.Name)x$($_.Count)" }) -join ' '
"$([DateTime]::UtcNow.ToString('HH:mm:ss')) WebView2 $edge | $new | $([W]::Of($Id) -join '; ')"
