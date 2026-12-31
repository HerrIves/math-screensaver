param([Parameter(Mandatory=$true)][string]$Output)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'This build script downloads the pinned installer compiler only on a disposable GitHub-hosted runner.'
}
$Repo = 'HerrIves/math-screensaver'
$RunId = 52882575274
$ArtifactId = 18295153859
$Revision = 'f88cc7f5f2d016000332a795112957fd9f17be11'
$ArtifactHash = '7216e235f7015a19ec9d55c1c9220e682948d609420fc366794bc72f479c49a0'
$PackageHash = '6a5121e4add78130b065a5c7a1029e2b981f32d3028c22b18dca236bfb084720'
$CompilerUrl = 'https://github.com/jrsoftware/issrc/releases/download/is-7_1_1/innosetup-7.1.1-x64.exe'
$CompilerHash = '8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0'
$Headers = @{Authorization="Bearer $env:GH_TOKEN";Accept='application/vnd.github+json';'X-GitHub-Api-Version'='2022-11-28'}
$Api = "https://api.github.com/repos/$Repo"
if (!(Test-Path -LiteralPath $Output)) { New-Item -ItemType Directory -Path $Output | Out-Null }
$Output = (Resolve-Path -LiteralPath $Output).Path
$Work = Join-Path $env:RUNNER_TEMP 'mathsaver-exact-installer'
New-Item -ItemType Directory -Path $Work | Out-Null
$run = Invoke-RestMethod -Headers $Headers -Uri "$Api/actions/runs/$RunId"
if ($run.head_sha -ne $Revision -or $run.run_attempt -ne 1 -or $run.event -ne 'pull_request' -or $run.name -ne 'Owner native platform TEST packages') {
    throw 'Package run does not identify the approved source and workflow'
}
$jobs = (Invoke-RestMethod -Headers $Headers -Uri "$Api/actions/runs/$RunId/jobs?per_page=100").jobs
$WindowsJob = @($jobs | Where-Object { $_.name -eq 'windows-package' })
if ($WindowsJob.Count -ne 1 -or $WindowsJob[0].conclusion -ne 'success') { throw 'Approved Windows package job did not pass' }
$artifacts = (Invoke-RestMethod -Headers $Headers -Uri "$Api/actions/runs/$RunId/artifacts?per_page=100").artifacts
$artifact = @($artifacts | Where-Object { $_.id -eq $ArtifactId })
if ($artifact.Count -ne 1 -or $artifact[0].expired -or $artifact[0].name -ne 'MathSaver-TEST-x86_64-pc-windows-msvc' -or $artifact[0].digest -ne "sha256:$ArtifactHash") {
    throw 'Expected exact verified Windows artifact (not expired)'
}
$outer = Join-Path $Work 'native-artifact.zip'
Invoke-WebRequest -Headers $Headers -Uri "$Api/actions/artifacts/$ArtifactId/zip" -OutFile $outer
if ((Get-FileHash -LiteralPath $outer -Algorithm SHA256).Hash.ToLowerInvariant() -ne $ArtifactHash) { throw 'Artifact bytes do not match approved SHA256' }
$Payload = Join-Path $Work 'payload'
python (Join-Path $PSScriptRoot 'prepare_payload.py') --artifact $outer --payload $Payload | Tee-Object -FilePath (Join-Path $Output 'source-receipt.json')
if ($LASTEXITCODE -ne 0) { throw 'Payload verification failed' }
$bin = Join-Path $Payload 'math-saver-native.exe'
$scr = Join-Path $Payload 'MathSaver.scr'
foreach ($file in @($bin,$scr)) {
    if ((Get-AuthenticodeSignature -LiteralPath $file).Status -ne 'NotSigned') { throw 'Unexpected source binary signature status' }
}
$stamp = Join-Path $Work 'approved-build-info.txt'
$stampProc = Start-Process -FilePath $bin -ArgumentList @('--build-info',('"' + $stamp + '"')) -Wait -PassThru -WindowStyle Hidden
if ($stampProc.ExitCode -ne 0 -or !(Test-Path -LiteralPath $stamp)) { throw 'Approved binary build-info failed' }
$stampText = Get-Content -Raw $stamp
if ($stampText -notmatch 'v1\.0\.0' -or !$stampText.Contains($Revision)) { throw 'Approved binary stamp mismatch' }
Copy-Item -LiteralPath $stamp -Destination (Join-Path $Output 'approved-build-info.txt')
$compilerInstaller = Join-Path $Work 'innosetup-7.1.1-x64.exe'
Invoke-WebRequest -Uri $CompilerUrl -OutFile $compilerInstaller
if ((Get-FileHash -LiteralPath $compilerInstaller -Algorithm SHA256).Hash.ToLowerInvariant() -ne $CompilerHash) { throw 'Pinned compiler download SHA256 mismatch' }
$signature = Get-AuthenticodeSignature -LiteralPath $compilerInstaller
if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.Subject -notmatch '(?:^|,\s*)CN=Pyrsys B\.V\.(?:,|$)') { throw 'Pinned vendor compiler installer signature invalid' }
$compilerDir = Join-Path $Work 'compiler'
$vendorLog = Join-Path $Output 'compiler-install.log'
$p = Start-Process -FilePath $compilerInstaller -ArgumentList @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-','/CURRENTUSER','/PORTABLE=1',('/DIR="' + $compilerDir + '"'),('/LOG="' + $vendorLog + '"')) -Wait -PassThru -WindowStyle Hidden
if ($p.ExitCode -ne 0) { throw "Verified Inno Setup installation failed ($($p.ExitCode))" }
$ISCC = Join-Path $compilerDir 'ISCC.exe'
if (!(Test-Path -LiteralPath $ISCC)) {
    if (Test-Path -LiteralPath $vendorLog) { Get-Content -LiteralPath $vendorLog | Select-Object -Last 30 }
    throw "Pinned compiler was not installed at $ISCC"
}
$compilerVersion = (Get-Item -LiteralPath $ISCC).VersionInfo
Write-Output ("Installed compiler file version: " + $compilerVersion.FileVersion + "; numeric " + $compilerVersion.FileMajorPart + "." + $compilerVersion.FileMinorPart + "." + $compilerVersion.FileBuildPart)
# The vendor's CLI reports the engine version; ISCC.exe's PE version
# resource is 0.0.0.0 in the verified official distribution.
$compilerSignature = Get-AuthenticodeSignature -LiteralPath $ISCC
if ($compilerSignature.Status -ne 'Valid' -or $compilerSignature.SignerCertificate.Subject -notmatch '(?:^|,\s*)CN=Pyrsys B\.V\.(?:,|$)') { throw 'Installed compiler Authenticode signature invalid' }
$engineVersion = (& $ISCC --version | Out-String).Trim()
Write-Output ("Verified compiler engine version: " + $engineVersion)
if ($LASTEXITCODE -ne 0 -or $engineVersion -ne '7.1.1') { throw 'Pinned Inno Setup compiler engine version mismatch' }
& $ISCC "/DPayloadDir=$Payload" "/DOutputDir=$Output" (Join-Path $PSScriptRoot 'MathSaver.iss') 2>&1 | Tee-Object -FilePath (Join-Path $Output 'compiler.log')
if ($LASTEXITCODE -ne 0) { throw 'Inno compiler failed' }
$Setup = Join-Path $Output 'MathSaver-1.0.0-Windows-x64-Setup.exe'
if (!(Test-Path -LiteralPath $Setup)) { throw 'Installer not generated' }
$setupHash = (Get-FileHash -LiteralPath $Setup -Algorithm SHA256).Hash.ToLowerInvariant()
$setupSignature = [string](Get-AuthenticodeSignature -LiteralPath $Setup).Status
if ($setupSignature -ne 'NotSigned') { throw 'Unexpected setup signature status' }
[ordered]@{
    version='1.0.0'
    source_revision=$Revision
    native_workflow_run=$RunId
    native_artifact_id=$ArtifactId
    native_artifact_sha256=$ArtifactHash
    native_package_sha256=$PackageHash
    setup_sha256=$setupHash
    setup_bytes=(Get-Item -LiteralPath $Setup).Length
    setup_authenticode=$setupSignature
    app_authenticode='NotSigned'
    compiler_version=$engineVersion
    compiler_download_url=$CompilerUrl
    compiler_download_sha256=$CompilerHash
    compiler_download_authenticode=[string]$signature.Status
    compiler_signer=$signature.SignerCertificate.Subject
    installed_compiler_authenticode=[string]$compilerSignature.Status
    note='Unsigned installer. SHA-256 integrity receipt, not executable signing or physical OS acceptance.'
} | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $Output 'INSTALLER-BUILD-INFO.json') -Encoding utf8
"$setupHash  MathSaver-1.0.0-Windows-x64-Setup.exe" | Set-Content -LiteralPath (Join-Path $Output 'SHA256SUMS.txt') -Encoding ascii
# Compile a non-distributed QA variant only to drive the same uninstall
# event/helper in the headless runner; the release Setup has no test hook.
$QaOutput = Join-Path $Work 'settings-cleanup-qa'
New-Item -ItemType Directory -Path $QaOutput | Out-Null
& $ISCC "/DPayloadDir=$Payload" "/DOutputDir=$QaOutput" '/DSettingsCleanupTest=1' (Join-Path $PSScriptRoot 'MathSaver.iss') 2>&1 | Tee-Object -FilePath (Join-Path $Output 'settings-cleanup-qa-compiler.log')
if ($LASTEXITCODE -ne 0) { throw 'Settings cleanup QA compiler failed' }
$SettingsQaSetup = Join-Path $QaOutput 'MathSaver-settings-cleanup-QA.exe'
if (!(Test-Path -LiteralPath $SettingsQaSetup)) { throw 'Settings cleanup QA installer not generated' }
& (Join-Path $PSScriptRoot 'smoke.ps1') -Setup $Setup -Output $Output -Payload $Payload -SettingsQaSetup $SettingsQaSetup
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Get-Content -LiteralPath (Join-Path $Output 'INSTALLER-BUILD-INFO.json')
