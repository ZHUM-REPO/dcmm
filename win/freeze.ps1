# Holds all threads of a program (as if it hung), or lets them go on.
param([int]$Id, [switch]$Resume)
Add-Type -Name P -Namespace N -MemberDefinition '[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr h); [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr h);'
$h = (Get-Process -Id $Id).Handle; if ($Resume) { "resumed: " + [N.P]::NtResumeProcess($h) } else { "held: " + [N.P]::NtSuspendProcess($h) }
