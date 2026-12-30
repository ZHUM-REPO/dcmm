param([int]$Id)
# Somebody who presses Cancel in every file window of a program.
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class C { public delegate bool P(IntPtr h, IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(P p, IntPtr l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
public static int Close(int id) { int n = 0; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == id && IsWindowVisible(h)) { var c = new StringBuilder(100); GetClassName(h, c, 100); if (c.ToString() == "#32770") { PostMessage(h, 0x10, IntPtr.Zero, IntPtr.Zero); n++; } } return true; }, IntPtr.Zero); return n; } }
"@
$n = 0; while (Get-Process -Id $Id -ErrorAction SilentlyContinue) { $n += [C]::Close($Id); Start-Sleep -Milliseconds 1500 }
"$n file window(s) cancelled"
