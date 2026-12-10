Add-Type -AssemblyName System.Windows.Forms,System.Drawing
Add-Type @"
using System;using System.Runtime.InteropServices;
public class W{[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")]public static extern IntPtr FindWindow(string c,string n);
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out RECT r);
[DllImport("user32.dll")]public static extern uint GetDpiForWindow(IntPtr h);
public struct RECT{public int L,T,R,B;}}
"@
[W]::SetProcessDPIAware()|Out-Null
$h=[W]::FindWindow("Shell_TrayWnd",$null);$r=New-Object W+RECT;[W]::GetWindowRect($h,[ref]$r)|Out-Null
"taskbar rect: $($r.L),$($r.T) -> $($r.R),$($r.B)  h=$($r.B-$r.T) w=$($r.R-$r.L) dpi=$([W]::GetDpiForWindow($h))"
$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
"AppsUseLightTheme=$((gp $p).AppsUseLightTheme) SystemUsesLightTheme=$((gp $p).SystemUsesLightTheme) Transparency=$((gp $p).EnableTransparency)"
"Accent: " + ('{0:X8}' -f (gp 'HKCU:\Software\Microsoft\Windows\DWM').AccentColor)
$w=$r.R-$r.L;$ht=$r.B-$r.T
$bmp=New-Object Drawing.Bitmap $w,$ht
$g=[Drawing.Graphics]::FromImage($bmp);$g.CopyFromScreen($r.L,$r.T,0,0,$bmp.Size)
$bmp.Save("$PSScriptRoot\..\refs_taskbar.png")
foreach($x in 5,100,200,300,400,600){ $c=$bmp.GetPixel($x,[int]($ht/2)); "px($x,mid)=#{0:X2}{1:X2}{2:X2}" -f $c.R,$c.G,$c.B }
# find where icons begin: scan row at mid for variance
$prev=$null;$first=$null
for($x=0;$x -lt $w;$x+=2){$c=$bmp.GetPixel($x,[int]($ht/2));if($prev -and ([math]::Abs($c.R-$prev.R)+[math]::Abs($c.G-$prev.G)+[math]::Abs($c.B-$prev.B)) -gt 40){$first=$x;break};$prev=$c}
"first strong change at x=$first"
