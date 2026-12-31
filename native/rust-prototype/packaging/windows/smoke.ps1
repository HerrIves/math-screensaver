param(
    [Parameter(Mandatory=$true)][string]$Setup,
    [Parameter(Mandatory=$true)][string]$Output,
    [Parameter(Mandatory=$true)][string]$Payload,
    [Parameter(Mandatory=$true)][string]$SettingsQaSetup
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Registry and uninstall smoke tests require a disposable GitHub-hosted Windows runner.'
}
# Windows may store an existing DOS 8.3 filename. Never enable short-name
# generation or modify a volume policy just to manufacture a regression test.
Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Text;
using System.Runtime.InteropServices;
public static class MathSaverPathAlias {
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
    static extern uint GetShortPathNameW(string source, StringBuilder dest, uint capacity);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
    static extern uint GetLongPathNameW(string source, StringBuilder dest, uint capacity);
    public static string DistinctExistingAlias(string path) {
        const int Capacity=32768;
        var shortBuffer=new StringBuilder(Capacity);
        uint shortLength=GetShortPathNameW(path,shortBuffer,(uint)Capacity);
        if(shortLength==0 || shortLength>=Capacity) return null;
        string alias=shortBuffer.ToString();
        if(String.Equals(path,alias,StringComparison.OrdinalIgnoreCase) || !File.Exists(alias))
            return null;
        var longBuffer=new StringBuilder(Capacity);
        uint longLength=GetLongPathNameW(alias,longBuffer,(uint)Capacity);
        if(longLength==0 || longLength>=Capacity ||
           !String.Equals(path,longBuffer.ToString(),StringComparison.OrdinalIgnoreCase))
            return null;
        return alias;
    }
}
'@
$Setup = (Resolve-Path -LiteralPath $Setup).Path
$Output = (Resolve-Path -LiteralPath $Output).Path
$Payload = (Resolve-Path -LiteralPath $Payload).Path
$SettingsQaSetup = (Resolve-Path -LiteralPath $SettingsQaSetup).Path
$Install = Join-Path $env:LOCALAPPDATA 'Programs\MathSaver'
$Programs = Join-Path ([Environment]::GetFolderPath('Programs')) 'MathSaver'
$Desktop = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Control Panel\Desktop', $true)
if (!$Desktop) { throw 'No writable test-user desktop registry key' }
if (Test-Path -LiteralPath $Install) { throw 'Expected fresh test-user install directory' }
if (Test-Path -LiteralPath $Programs) { throw 'Expected fresh test-user Start menu directory' }
$Manifest = Get-Content -Raw (Join-Path $Payload 'BUILD-INFO.json') | ConvertFrom-Json
$results = [ordered]@{}
$profiles = @(
    (Join-Path $env:LOCALAPPDATA 'HerrIves\MathSaver\data'),
    (Join-Path $env:LOCALAPPDATA 'HerrIves\MathSaver\data\profile-v1.1')
)
if (Test-Path -LiteralPath $profiles[0]) {
    throw 'Expected a fresh synthetic profile. Refusing to run profile removal controls against an existing profile.'
}
$marks = @{}
foreach ($dir in $profiles) {
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $mark = Join-Path $dir 'installer-qa-preserve.txt'
    if (Test-Path -LiteralPath $mark) { throw "Unexpected test marker: $mark" }
    "synthetic profile marker $dir" | Set-Content -LiteralPath $mark -Encoding UTF8
    $marks[$mark] = (Get-FileHash -LiteralPath $mark -Algorithm SHA256).Hash
}
function Read-Setting([string]$Name) {
    if ($Desktop.GetValueNames() -contains $Name) {
        return [ordered]@{
            Exists = $true
            Value = $Desktop.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            Kind = [string]$Desktop.GetValueKind($Name)
        }
    }
    return [ordered]@{ Exists = $false; Value = $null; Kind = $null }
}
$original = Read-Setting 'SCRNSAVE.EXE'
$locked = @{}
foreach ($name in @('ScreenSaveActive','ScreenSaveTimeOut','ScreenSaverIsSecure')) {
    $locked[$name] = (Read-Setting $name | ConvertTo-Json -Compress)
}
function Restore-Original {
    if ($original.Exists) {
        $Desktop.SetValue('SCRNSAVE.EXE', $original.Value, [Microsoft.Win32.RegistryValueKind]$original.Kind)
    } else {
        $Desktop.DeleteValue('SCRNSAVE.EXE', $false)
    }
}
function Assert-Settings([bool]$Exists,[string]$Value) {
    $now = Read-Setting 'SCRNSAVE.EXE'
    if ($now.Exists -ne $Exists -or ($Exists -and ($now.Value -cne $Value))) {
        throw "Unexpected screen saver registry value: $($now | ConvertTo-Json -Compress)"
    }
    foreach ($name in $locked.Keys) {
        if ((Read-Setting $name | ConvertTo-Json -Compress) -cne $locked[$name]) {
            throw "Installer changed unrelated screen saver setting $name!"
        }
    }
    foreach ($mark in $marks.Keys) {
        if (!(Test-Path -LiteralPath $mark) -or (Get-FileHash -LiteralPath $mark -Algorithm SHA256).Hash -ne $marks[$mark]) {
            throw "User profile marker changed: $mark"
        }
    }
}
function Run-Setup([string]$Case,[bool]$Register,[string]$Installer=$Setup) {
    $args = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-', ('/LOG="' + (Join-Path $Output "$Case-install.log") + '"'))
    if ($Register) { $args += '/TASKS=registerscreensaver' }
    $p = Start-Process -FilePath $Installer -ArgumentList $args -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode -ne 0) { throw "$Case setup failed ($($p.ExitCode))" }
    foreach ($name in @('math-saver-native.exe','MathSaver.scr')) {
        $path = Join-Path $Install $name
        if (!(Test-Path -LiteralPath $path) -or ((Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Manifest.binary_sha256)) {
            throw "$Case installed binary hash wrong: $name"
        }
        if ((Get-AuthenticodeSignature -LiteralPath $path).Status -ne 'NotSigned') { throw 'Unexpected binary signature status' }
    }
    $installed = Get-Content -Raw (Join-Path $Install 'BUILD-INFO.json') | ConvertFrom-Json
    if ($installed.version -ne '1.0.0' -or $installed.source_revision -ne $Manifest.source_revision) {
        throw 'Installed build manifest mismatch'
    }
    $shell = New-Object -ComObject WScript.Shell
    foreach ($entry in @(@('Preview','--window'),@('Settings','/c'))) {
        $lnk = Join-Path $Programs ($entry[0] + '.lnk')
        if (!(Test-Path -LiteralPath $lnk)) { throw "Missing shortcut $lnk" }
        $shortcut = $shell.CreateShortcut($lnk)
        if ($shortcut.TargetPath -ne (Join-Path $Install 'math-saver-native.exe') -or $shortcut.Arguments -ne $entry[1]) {
            throw "Bad shortcut target/arguments $lnk"
        }
    }
    if (!(Test-Path -LiteralPath (Join-Path $Install 'licenses\THIRD_PARTY.txt'))) { throw 'Missing license payload' }
}
function Run-Uninstall([string]$Case,[string]$QaChoice='') {
    $un = Join-Path $Install 'unins000.exe'
    if (!(Test-Path -LiteralPath $un)) { throw 'Missing uninstaller' }
    $args = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART',('/LOG="' + (Join-Path $Output "$Case-uninstall.log") + '"'))
    if ($QaChoice) { $args += $QaChoice }
    $p = Start-Process -FilePath $un -ArgumentList $args -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode -ne 0) { throw "$Case uninstall failed ($($p.ExitCode))" }
    for ($i=0; $i -lt 20 -and (Test-Path -LiteralPath $Install); $i++) { Start-Sleep -Milliseconds 500 }
    foreach ($name in @('math-saver-native.exe','MathSaver.scr','BUILD-INFO.json','unins000.exe')) {
        if (Test-Path -LiteralPath (Join-Path $Install $name)) { throw "$Case uninstall left managed file $name" }
    }
    foreach ($name in @('Preview.lnk','Settings.lnk','Uninstall.lnk')) {
        if (Test-Path -LiteralPath (Join-Path $Programs $name)) { throw "$Case uninstall left managed shortcut $name" }
    }
    $state = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\HerrIves\MathSaverInstaller')
    if ($state) {
        try { if ($state.GetValueNames() -contains 'PreviousSaver') { throw 'Uninstall left selection backup' } }
        finally { $state.Dispose() }
    }
}
function Render-Installed {
    $exe = Join-Path $Install 'math-saver-native.exe'
    $stamp = Join-Path $Output 'installed-build-info.txt'
    $p = Start-Process -FilePath $exe -ArgumentList @('--build-info',('"' + $stamp + '"')) -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode -ne 0 -or !(Test-Path -LiteralPath $stamp)) { throw 'Installed build-info entry point failed' }
    $text = Get-Content -Raw $stamp
    if ($text -notmatch 'v1\.0\.0' -or !$text.Contains($Manifest.source_revision)) { throw 'Installed build stamp does not identify approved source' }
    $profile = Join-Path $env:RUNNER_TEMP 'test-installed-native-profile'
    New-Item -ItemType Directory -Path $profile -Force | Out-Null
    '{"palette":"Stardust Nebula","point_effect":"Comet","speed":0.6}' | Set-Content -LiteralPath (Join-Path $profile 'curves.json') -NoNewline -Encoding utf8
    '1' | Set-Content -LiteralPath (Join-Path $profile 'tour-seen') -NoNewline
    $ppm = Join-Path $Output 'installed-render.ppm'
    $p = Start-Process -FilePath $exe -ArgumentList @('--backend','auto','--profile',('"' + $profile + '"'),'--curve','Trefoil','--capture-size','1280x720','--capture-phase','1370','--capture-frames','2','--capture-local-time','2026-12-29T14:30:07','--capture',('"' + $ppm + '"')) -Wait -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $Output 'installed-stdout.txt') -RedirectStandardError (Join-Path $Output 'installed-stderr.txt')
    if ($p.ExitCode -ne 0) { throw "Installed offscreen preview failed ($($p.ExitCode))" }
    python -c "import pathlib,sys; p=pathlib.Path(sys.argv[1]); data=[p.with_name('installed-render-000.ppm').read_bytes(),p.with_name('installed-render-001.ppm').read_bytes()]; h=bytes([10]).join([b'P6',b'1280 720',b'255',b'']); assert all(d.startswith(h) and len(d)==len(h)+1280*720*3 for d in data); assert all(sum(any(rgb) for rgb in zip(d[len(h)::3],d[len(h)+1::3],d[len(h)+2::3]))>1000 for d in data); assert data[0]!=data[1]" $ppm
    if ($LASTEXITCODE -ne 0) { throw 'Installed images malformed, empty or identical' }
    $adapterLog = Get-Content -Raw (Join-Path $Output 'installed-stderr.txt')
    if ($adapterLog -notmatch 'Microsoft Basic Render Driver' -or $adapterLog -notmatch 'Dx12') {
        throw 'Expected hosted WARP/DX12 installed offscreen evidence'
    }
    $results['installed_render'] = 'PASS: hosted WARP/DX12 offscreen only (no physical display or UI acceptance)'
}
try {
    $prior = 'C:\Windows\System32\scrnsave.scr'
    $other = 'C:\Windows\System32\Mystify.scr'
    $Desktop.SetValue('SCRNSAVE.EXE',$prior,[Microsoft.Win32.RegistryValueKind]::String)
    Run-Setup 'default' $false
    Assert-Settings $true $prior
    Render-Installed
    Run-Setup 'in-place-reinstall' $false
    Assert-Settings $true $prior
    $results['in_place_reinstall_preserves_profile'] = 'PASS'
    # Test-only selection flag must have no effect on the production uninstaller.
    Run-Uninstall 'default' '/QA-DELETE-SETTINGS'
    Assert-Settings $true $prior
    $results['default_install_and_uninstall'] = 'PASS'
    Run-Setup 'selected' $true
    Assert-Settings $true (Join-Path $Install 'MathSaver.scr')
    Run-Uninstall 'selected'
    Assert-Settings $true $prior
    $results['optional_selection_and_restore'] = 'PASS'
    # Exercise exactly the spelling Windows can produce, but only when
    # a distinct on-disk alias is actually available and provably ours.
    Run-Setup 'short-selected' $true
    $ownedPath = Join-Path $Install 'MathSaver.scr'
    Assert-Settings $true $ownedPath
    $ownAlias = [MathSaverPathAlias]::DistinctExistingAlias($ownedPath)
    if ($ownAlias) {
        Write-Output "Hosted screen saver alias differs: $ownAlias"
        $Desktop.SetValue('SCRNSAVE.EXE',$ownAlias,[Microsoft.Win32.RegistryValueKind]::String)
        Assert-Settings $true $ownAlias
        Run-Uninstall 'short-selected'
        try {
            Assert-Settings $true $prior
            $results['short_own_selection_restored'] = 'PASS: existing distinct 8.3 alias round-trips to installed SCR'
        } catch {
            $results['short_own_selection_restored'] = 'FAIL: verified alias to installed SCR was not restored'
            throw
        }
    } else {
        Run-Uninstall 'short-selected'
        Assert-Settings $true $prior
        $results['short_own_selection_restored'] = 'SKIPPED: hosted volume/path has no proven distinct 8.3 alias'
    }
    # Negative case: exact same binary at an unrelated filename. Never execute it;
    # neither identity by bytes nor the filename alone may authorize deleting it.
    Run-Setup 'short-other' $true
    $otherPath = Join-Path $env:RUNNER_TEMP 'MathSaver-Alternative-Unrelated-ScreenSaver.scr'
    if (Test-Path -LiteralPath $otherPath) { throw 'Unexpected collision with test-only SCR' }
    Copy-Item -LiteralPath (Join-Path $Install 'MathSaver.scr') -Destination $otherPath
    $otherAlias = [MathSaverPathAlias]::DistinctExistingAlias($otherPath)
    $alternateValue = if ($otherAlias) { $otherAlias } else { $otherPath }
    $Desktop.SetValue('SCRNSAVE.EXE',$alternateValue,[Microsoft.Win32.RegistryValueKind]::String)
    Run-Uninstall 'short-other'
    Assert-Settings $true $alternateValue
    if (!(Test-Path -LiteralPath $otherPath)) { throw 'Uninstall removed unrelated saver' }
    $results['short_other_selection_retained'] = if ($otherAlias) {
        'PASS: existing unrelated distinct 8.3 alias retained'
    } else { 'SKIPPED 8.3: unrelated long path retained' }
    Run-Setup 'changed' $true
    Assert-Settings $true (Join-Path $Install 'MathSaver.scr')
    $Desktop.SetValue('SCRNSAVE.EXE',$other,[Microsoft.Win32.RegistryValueKind]::String)
    Run-Uninstall 'changed'
    Assert-Settings $true $other
    $results['manual_other_selection_retained'] = 'PASS'
    $Desktop.DeleteValue('SCRNSAVE.EXE',$false)
    Run-Setup 'absent' $true
    Assert-Settings $true (Join-Path $Install 'MathSaver.scr')
    Run-Uninstall 'absent'
    Assert-Settings $false ''
    $results['absent_selection_restored'] = 'PASS'
    $results['profile_preservation_and_unchanged_lock_settings'] = 'PASS'
    # Real uninstaller subprocesses from a separately compiled QA variant
    # exercise the production helper and event ordering, not the interactive UI.
    $outside = Join-Path $env:RUNNER_TEMP 'mathsaver-profile-foreign'
    if (Test-Path -LiteralPath $outside) { throw 'Foreign fixture collision' }
    New-Item -ItemType Directory -Path $outside | Out-Null
    $foreign = Join-Path $outside 'unrelated.txt'
    $parentFile = Join-Path (Split-Path -Parent $profiles[0]) 'installer-qa-outside-profile.txt'
    if (Test-Path -LiteralPath $parentFile) { throw 'Profile parent fixture collision' }
    'outside profile' | Set-Content -LiteralPath $foreign -NoNewline
    'profile parent, not profile' | Set-Content -LiteralPath $parentFile -NoNewline
    $foreignMarks = @{}
    foreach ($path in @($foreign,$parentFile)) {
        $foreignMarks[$path] = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash
    }
    function Assert-Foreign {
        foreach ($path in $foreignMarks.Keys) {
            if (!(Test-Path -LiteralPath $path) -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash -ne $foreignMarks[$path]) {
                throw "Profile cleanup touched unrelated file $path"
            }
        }
    }
    $childJunction = Join-Path $profiles[0] 'installer-qa-junction'
    New-Item -ItemType Junction -Path $childJunction -Target $outside | Out-Null
    Run-Setup 'qa-unchecked' $false $SettingsQaSetup
    Run-Uninstall 'qa-unchecked'
    Assert-Settings $false ''
    Assert-Foreign
    $results['qa_unchecked_preserves_profile'] = 'PASS'
    Run-Setup 'qa-cancel' $false $SettingsQaSetup
    $un = Join-Path $Install 'unins000.exe'
    $p = Start-Process -FilePath $un -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/QA-CANCEL-SETTINGS',('/LOG="' + (Join-Path $Output 'qa-cancel-uninstall.log') + '"')) -Wait -PassThru -WindowStyle Hidden
    if ($p.ExitCode -eq 0 -or !(Test-Path -LiteralPath (Join-Path $Install 'MathSaver.scr'))) {
        throw 'Cancelled uninstallation did not preserve the installation'
    }
    Assert-Settings $false ''
    Assert-Foreign
    $results['qa_cancel_preserves_install_and_profile'] = 'PASS'
    Run-Uninstall 'qa-selected' '/QA-DELETE-SETTINGS'
    if (Test-Path -LiteralPath $profiles[0]) { throw 'Selected profile deletion left the profile directory' }
    foreach ($mark in $marks.Keys) {
        if (Test-Path -LiteralPath $mark) { throw 'Selected profile cleanup left its marker' }
    }
    Assert-Foreign
    $marks = @{}
    Assert-Settings $false ''
    $results['qa_selected_removes_profile_only'] = 'PASS: nested junction target and parent file retained'

    # A redirected profile root is not the reviewed local directory. Even
    # a confirmed selection must retain that junction and its destination.
    New-Item -ItemType Junction -Path $profiles[0] -Target $outside | Out-Null
    Run-Setup 'qa-redirected' $false $SettingsQaSetup
    Run-Uninstall 'qa-redirected' '/QA-DELETE-SETTINGS'
    $redirected = Get-Item -LiteralPath $profiles[0] -Force
    if (!(($redirected.Attributes -band [IO.FileAttributes]::ReparsePoint))) {
        throw 'Profile cleanup removed or changed a redirected profile root'
    }
    Assert-Foreign
    Assert-Settings $false ''
    $results['qa_redirected_profile_retained'] = 'PASS: junction root and destination retained'
    $results['interactive_checkbox'] = 'NOT VERIFIED: hosted tests select via separate QA build; actual UI requires interactive verification'
} finally {
    Restore-Original
    $Desktop.Dispose()
    $results | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $Output 'installer-smoke-results.json') -Encoding utf8
}
$results | ConvertTo-Json -Depth 5
