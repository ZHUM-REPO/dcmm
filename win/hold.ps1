# Keeps the name by which a second DCMM finds the first one, and lets nobody open it: as when the first one runs as administrator.
Add-Type @"
using System; using System.Runtime.InteropServices;
public class H {
[StructLayout(LayoutKind.Sequential)] public struct SA { public int n; public IntPtr sd; public int inherit; }
[DllImport("advapi32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool ConvertStringSecurityDescriptorToSecurityDescriptorW(string s, uint rev, out IntPtr sd, out uint size);
[DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)] static extern IntPtr CreateMutexW(ref SA a, bool own, string name);
[DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode, EntryPoint="CreateMutexW")] static extern IntPtr Plain(IntPtr a, bool own, string name);
public static string Do(string name) { IntPtr sd; uint size; var made = ConvertStringSecurityDescriptorToSecurityDescriptorW("D:P(A;;GA;;;SY)", 1, out sd, out size); var a = new SA(); a.n = Marshal.SizeOf(typeof(SA)); a.sd = sd; var h = CreateMutexW(ref a, false, name); var e = Marshal.GetLastWin32Error(); var again = Plain(IntPtr.Zero, true, name); var e2 = Marshal.GetLastWin32Error(); return "described " + made + ", made " + (h != IntPtr.Zero) + " (" + e + "), opened again " + (again != IntPtr.Zero) + " (" + e2 + ")"; } }
"@
[H]::Do("com.dcmm.modmanager-sim") + " in session " + (Get-Process -Id $PID).SessionId
Start-Sleep 900
