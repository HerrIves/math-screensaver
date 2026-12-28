$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Probe {
  [StructLayout(LayoutKind.Sequential)] public struct RECT {public int Left,Top,Right,Bottom;}
  [StructLayout(LayoutKind.Sequential)] public struct POINT {public int X,Y;}
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref POINT p);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags,uint dx,uint dy,uint dwData,UIntPtr dwExtraInfo);
  [DllImport("user32.dll")] public static extern void keybd_event(byte bVk,byte bScan,uint dwFlags,UIntPtr dwExtraInfo);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
}
'@
[Probe]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
function Capture($h,$name) {
  if ([Probe]::GetForegroundWindow() -ne $h) {throw 'App is not actual foreground'}
  $rect=New-Object 'Probe+RECT'; [Probe]::GetClientRect($h,[ref]$rect) | Out-Null
  $origin=New-Object 'Probe+POINT'; [Probe]::ClientToScreen($h,[ref]$origin) | Out-Null
  $w=$rect.Right; $height=$rect.Bottom
  if ($w -lt 320 -or $height -lt 240) {throw 'Client too small'}
  $bmp=New-Object System.Drawing.Bitmap($w,$height)
  $g=[System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($origin.X,$origin.Y,0,0,$bmp.Size)
  $g.Dispose()
  $bmp.Save((Join-Path $PWD "evidence/$name.png"))
  $lit=0
  for($y=15;$y -lt $height;$y+=8){for($x=15;$x -lt $w;$x+=8){$p=$bmp.GetPixel($x,$y);if([Math]::Max($p.R,[Math]::Max($p.G,$p.B)) -gt 40){$lit++}}}
  $bmp.Dispose()
  Write-Host "CAPTURE $name client=$w x $height origin=$($origin.X),$($origin.Y) lit=$lit"
  if($lit -lt 5 -or $lit -gt ($w*$height/64*.48)){throw 'No visible rendered app pixels or startup white screen'}
  return @{w=$w;h=$height;x=$origin.X;y=$origin.Y}
}

function Rows($path) {
  if(!(Test-Path $path)){return @()}
  @(Get-Content $path -ErrorAction SilentlyContinue | Where-Object {$_ -like 'PRESENT *'} | ForEach-Object {
    $f=$_ -split ' '
    if($f.Count -eq 11){[PSCustomObject]@{frames=[int]$f[1];wall=[double]$f[2];phase=$f[3];yaw=$f[4];pitch=$f[5];zoom=$f[6];mode=$f[7];auto=$f[8];paused=$f[9];scene=$f[10]}}
  })
}
function Wait-Row($path,[scriptblock]$predicate,$after=0,$timeout=25){
  $end=(Get-Date).AddSeconds($timeout)
  do {
    $matches=@(Rows $path | Where-Object {$_.frames -gt $after -and (& $predicate $_)})
    if($matches.Count){Write-Host "OBSERVED $($matches[0] | ConvertTo-Json -Compress)";return $matches[0]}
    Start-Sleep -Milliseconds 120
  } while((Get-Date) -lt $end)
  throw "Timeout waiting state after $after"
}
function Same-Frozen($a,$b){
 foreach($key in @('phase','yaw','pitch','zoom','mode','auto','scene')){
  if($a.$key -ne $b.$key){throw "Frozen field changed $key : $($a.$key) -> $($b.$key)"}
 }
}
function Move-To($x,$y){[Probe]::SetCursorPos($x+4,$y)|Out-Null;Start-Sleep -Milliseconds 120;[Probe]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 350}
function Click-At($x,$y){Move-To $x $y;[Probe]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 50;[Probe]::mouse_event(4,0,0,0,[UIntPtr]::Zero)}
function Key($code){[Probe]::keybd_event($code,0,0,[UIntPtr]::Zero);[Probe]::keybd_event($code,0,2,[UIntPtr]::Zero)}
$profile=New-Item -ItemType Directory -Force 'head-profile'
New-Item -ItemType File -Force (Join-Path $profile.FullName 'tour-seen')|Out-Null
$path=Join-Path $PWD 'evidence/windows-trace.log'
$env:R106_TRACE=$path
$p=Start-Process -FilePath (Join-Path $PWD 'head.exe') -ArgumentList @('--profile',('"' + $profile.FullName + '"'),'--curve','Trefoil','--garland') -PassThru
try {
 $h=[IntPtr]::Zero
 for($i=0;$i -lt 30;$i++){Start-Sleep -Milliseconds 500;$p.Refresh();if($p.HasExited){throw "app exited $($p.ExitCode)"};$h=$p.MainWindowHandle;if($h -ne [IntPtr]::Zero -and [Probe]::IsWindowVisible($h)){break}}
 if($h -eq [IntPtr]::Zero){throw 'No visible window'}
 [Probe]::SetForegroundWindow($h)|Out-Null
 $null=Wait-Row $path {param($r)$r.mode -eq 'Orbit'} 0 30
 Start-Sleep -Seconds 6
 $r=$null
 for($j=0;$j -lt 12;$j++){try{$r=Capture $h 'windows-running';break}catch{Start-Sleep -Seconds 1}}
 if(!$r){throw 'No actual visible initial scene'}
 $scale=[Probe]::GetDpiForWindow($h)/96.0
 $w=$r.w/$scale;$v=$r.h/$scale
 $lower=[Math]::Min(.95*$v+13,$v-15)
 $x=[int]($r.x+(.04*$w+27)*$scale);$y=[int]($r.y+$lower*$scale)
 $n=(Rows $path)[-1].frames
 Click-At $x $y
 $frozen=Wait-Row $path {param($r)$r.paused -eq 'true'} $n
 Start-Sleep -Milliseconds 900
 $null=Capture $h 'windows-paused'
 Start-Sleep -Seconds 7
 $n=(Rows $path)[-1].frames
 Move-To $x $y
 $awake=Wait-Row $path {param($r)$r.paused -eq 'true'} $n
 Same-Frozen $frozen $awake
 $null=Capture $h 'windows-paused-awake'
 Key 32
 $resumed=Wait-Row $path {param($r)$r.paused -eq 'false'} $awake.frames
 if($resumed.phase -ne $frozen.phase -or $resumed.scene -ne $frozen.scene){throw 'Resume jumped'}
 foreach($mode in @('Center','Chase')){
   $n=(Rows $path)[-1].frames;Key 71
   $null=Wait-Row $path {param($r)$r.mode -eq $mode -and $r.auto -eq 'false'} $n
 }
 $n=(Rows $path)[-1].frames;Key 71
 $auto=Wait-Row $path {param($r)$r.auto -eq 'true'} $n
 Key 32
 $autoFreeze=Wait-Row $path {param($r)$r.auto -eq 'true' -and $r.paused -eq 'true'} $auto.frames
 Start-Sleep -Seconds 7
 $n=(Rows $path)[-1].frames;Move-To $x $y
 $autoAwake=Wait-Row $path {param($r)$r.auto -eq 'true' -and $r.paused -eq 'true'} $n
 Same-Frozen $autoFreeze $autoAwake
 $null=Capture $h 'windows-auto-paused'
 Key 32
 $autoResume=Wait-Row $path {param($r)$r.auto -eq 'true' -and $r.paused -eq 'false'} $autoAwake.frames
 if($autoResume.phase -ne $autoFreeze.phase -or $autoResume.scene -ne $autoFreeze.scene){throw 'Auto resume jumped'}
 $next=Wait-Row $path {param($r)$r.auto -eq 'true' -and $r.mode -ne $autoResume.mode} $autoResume.frames 25
 $null=Capture $h 'windows-auto-resumed'
 @{frozen=$frozen;awake=$awake;resumed=$resumed;autoFreeze=$autoFreeze;autoAwake=$autoAwake;autoResume=$autoResume;next=$next}|ConvertTo-Json -Depth 4|Out-File evidence/windows-result.json
 Write-Host 'R106_WINDOWS_ACTUAL_PAUSE_PASS'
} finally {if(!$p.HasExited){Stop-Process -Id $p.Id -Force};if(Test-Path $path){Get-Content $path|Select-Object -Last 60|ForEach-Object{Write-Host $_}}}
