param([int]$Id, [int]$Button = 0)
# Answers DCMM's plain message (6: Yes, 7: No), or closes its window (no button given).
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class A { public delegate bool P(IntPtr h, IntPtr l);
[DllImport("user32.dll")] static extern bool EnumWindows(P p, IntPtr l);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
[DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
[DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
public static string Do(int id, string cls, uint message, int w) { var said = "no " + cls; EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); var c = new StringBuilder(200); GetClassName(h, c, 200); if (p == id && c.ToString() == cls) said = cls + ": " + PostMessage(h, message, (IntPtr)w, IntPtr.Zero); return true; }, IntPtr.Zero); return said; } }
"@
if ($Button) { [A]::Do($Id, "#32770", 0x111, $Button) } else { [A]::Do($Id, "Tauri Window", 0x10, 0) }
