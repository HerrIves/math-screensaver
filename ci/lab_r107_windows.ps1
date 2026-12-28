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
function Test-Interval($name,$interval,$explicit) {
 $profile=New-Item -ItemType Directory -Force "$name-profile"
 New-Item -ItemType File -Force (Join-Path $profile.FullName 'tour-seen')|Out-Null
 if($explicit){Set-Content -NoNewline -Encoding utf8 -Path (Join-Path $profile.FullName 'auto-camera-interval.txt') -Value "$interval"}
 $path=Join-Path $PWD "evidence/$name-trace.log"
 $env:R106_TRACE=$path
 $p=Start-Process -FilePath (Join-Path $PWD 'head.exe') -ArgumentList @('--profile',('"' + $profile.FullName + '"'),'--curve','Trefoil','--garland','--auto-track') -PassThru
 try {
  $h=[IntPtr]::Zero
  for($i=0;$i -lt 30;$i++){Start-Sleep -Milliseconds 500;$p.Refresh();if($p.HasExited){throw "app exited $($p.ExitCode)"};$h=$p.MainWindowHandle;if($h -ne [IntPtr]::Zero -and [Probe]::IsWindowVisible($h)){break}}
  if($h -eq [IntPtr]::Zero){throw 'No visible window'}
  [Probe]::SetForegroundWindow($h)|Out-Null
  $initial=Wait-Row $path {param($r)$r.mode -eq 'Orbit' -and $r.auto -eq 'true'} 0 30
  $first=Wait-Row $path {param($r)$r.mode -eq 'Center' -and $r.auto -eq 'true'} $initial.frames 30
  $actual=$first.wall-$initial.wall
  if($actual -lt ($interval-0.6) -or $actual -gt ($interval+12)){throw "Observed dwell $actual outside bounded native window for $interval"}
  Start-Sleep -Milliseconds 900
  $null=Capture $h "$name-first-transition"
  Key 32
  $frozen=Wait-Row $path {param($r)$r.auto -eq 'true' -and $r.paused -eq 'true'} $first.frames
  Start-Sleep -Seconds 7
  $n=(Rows $path)[-1].frames
  [Probe]::SetCursorPos(100,100)|Out-Null;Start-Sleep -Milliseconds 200;[Probe]::SetCursorPos(104,100)|Out-Null
  $awake=Wait-Row $path {param($r)$r.auto -eq 'true' -and $r.paused -eq 'true'} $n
  Same-Frozen $frozen $awake
  Key 32
  $resume=Wait-Row $path {param($r)$r.auto -eq 'true' -and $r.paused -eq 'false'} $awake.frames
  if($resume.phase -ne $frozen.phase -or $resume.scene -ne $frozen.scene){throw 'Resume jumped'}
  $next=Wait-Row $path {param($r)$r.auto -eq 'true' -and $r.mode -ne $resume.mode} $resume.frames 30
  $null=Capture $h "$name-resumed-transition"
  @{requested_interval=$interval;actual_first_dwell=$actual;remaining_after_resume=$next.wall-$resume.wall;initial=$initial;first=$first;frozen=$frozen;awake=$awake;resume=$resume;next=$next}|ConvertTo-Json -Depth 4|Out-File "evidence/$name-result.json"
  Write-Host "R107_WINDOWS_ACTUAL_INTERVAL_PASS $name $actual"
 } finally {if(!$p.HasExited){Stop-Process -Id $p.Id -Force};if(Test-Path $path){Get-Content $path|Select-Object -Last 60|ForEach-Object{Write-Host $_}}}
}
Test-Interval 'default10' 10 $false
Test-Interval 'saved5' 5 $true
