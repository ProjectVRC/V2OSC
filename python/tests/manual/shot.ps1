
Add-Type -AssemblyName System.Drawing
Add-Type 'using System;using System.Runtime.InteropServices;public class W{[DllImport("user32.dll")]public static extern IntPtr FindWindow(string c,string t);[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr d,uint f);[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();public struct R{public int L,T,Rr,B;}}'
[W]::SetProcessDPIAware()|Out-Null
$h=[W]::FindWindow([NullString]::Value,'V2OSC smoke');$r=New-Object W+R;[W]::GetWindowRect($h,[ref]$r)|Out-Null
$b=New-Object System.Drawing.Bitmap(($r.Rr-$r.L),($r.B-$r.T));$g=[System.Drawing.Graphics]::FromImage($b);$d=$g.GetHdc()
[W]::PrintWindow($h,$d,2)|Out-Null;$g.ReleaseHdc($d);$b.Save($env:OUT)
