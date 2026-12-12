[CmdletBinding()]
param([switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    $version = (& python -c "import tomllib; print(tomllib.load(open('Cargo.toml','rb'))['workspace']['package']['version'])").Trim()
    if ($LASTEXITCODE -ne 0 -or $version -notmatch '^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-beta\.[1-9]\d*)?$') { throw 'Installer needs a MAJOR.MINOR.PATCH[-beta.N] workspace version.' }
    if ($env:VERSION -and $env:VERSION -ne $version) { throw 'Release VERSION differs from Cargo.toml.' }
    if (!$SkipBuild) {
        & "$PSScriptRoot/build-windows.ps1" -Release
    }
    $exe = Join-Path $root 'target/release/iptv-app.exe'
    & python "$PSScriptRoot/ci/check-windows-icon.py" $exe
    if ($LASTEXITCODE -ne 0) { throw 'Executable icon verification failed.' }
    $compiler = & "$PSScriptRoot/ci/setup-inno.ps1"
    $stage = Join-Path $root "target/windows-package/$([guid]::NewGuid())/Patina"
    New-Item -ItemType Directory -Force $stage | Out-Null
    [IO.File]::WriteAllText((Join-Path $stage 'patina-package'), 'exe')
    Copy-Item -LiteralPath $exe -Destination (Join-Path $stage 'Patina.exe')
    Copy-Item -LiteralPath (Join-Path $root 'target/mpv/libmpv-2.dll') -Destination $stage
    foreach ($angleDll in @('libEGL.dll', 'libGLESv2.dll')) {
        $src = Join-Path $root "target/mpv/$angleDll"
        if (Test-Path $src) {
            Copy-Item -LiteralPath $src -Destination $stage
        }
    }
    Copy-Item -LiteralPath (Join-Path $root 'crates/iptv-app/icon.ico') -Destination $stage
    Copy-Item -LiteralPath (Join-Path $root 'tools/earshot-live.py') -Destination (Join-Path $stage 'earshot-live.py')
    # App-local VC runtime: installation must not require Visual Studio or elevation.
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    $vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    $runtime = Get-ChildItem -Path "$vs/VC/Redist/MSVC/*/x64/Microsoft.VC143.CRT" -Directory |
        Sort-Object FullName -Descending | Select-Object -First 1
    if (!$runtime) { throw 'Visual C++ x64 redistributable runtime is missing.' }
    foreach ($name in @('vcruntime140.dll', 'vcruntime140_1.dll')) {
        Copy-Item -LiteralPath (Join-Path $runtime.FullName $name) -Destination $stage
    }
    & python "$PSScriptRoot/ci/windows-notices.py" $stage
    if ($LASTEXITCODE -ne 0) { throw 'Windows package notices failed.' }
    # Bundle prebuilt transcribe.cpp v0.6.0 Windows x64 CPU+Vulkan runtime so local
    # Cohere Transcribe 2.0 Nano Q8_0 runs natively on Windows without Python.
    $transcribeCache = Join-Path $root 'target/transcribe-runtime-windows'
    if (!(Test-Path (Join-Path $transcribeCache 'transcribe.dll'))) {
        New-Item -ItemType Directory -Force $transcribeCache | Out-Null
        $transcribeArchive = Join-Path $transcribeCache 'transcribe-native-0.6.0-windows-x86_64-cpu-vulkan.tar.gz'
        Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/handy-computer/transcribe.cpp/releases/download/v0.6.0/transcribe-native-0.6.0-windows-x86_64-cpu-vulkan.tar.gz' -OutFile $transcribeArchive
        & tar -xzf $transcribeArchive --strip-components=1 -C $transcribeCache
        if ($LASTEXITCODE -ne 0) { throw 'Failed to extract Windows transcribe.cpp runtime.' }
        Remove-Item -LiteralPath $transcribeArchive -Force -ErrorAction SilentlyContinue
    }
    if (Test-Path (Join-Path $transcribeCache 'transcribe.dll')) {
        $transcribeStage = Join-Path $stage 'transcribe'
        $transcribeNotices = Join-Path $stage 'notices/transcribe-cpp'
        New-Item -ItemType Directory -Force $transcribeStage, $transcribeNotices | Out-Null
        Get-ChildItem -Path $transcribeCache -Filter '*.dll' | Copy-Item -Destination $transcribeStage
        $contract = Join-Path $transcribeCache 'contract.json'
        if (Test-Path $contract) { Copy-Item -LiteralPath $contract -Destination $transcribeNotices }
        $trLicenses = Join-Path $transcribeCache 'licenses'
        if (Test-Path $trLicenses) { Copy-Item -Path (Join-Path $trLicenses '*') -Destination $transcribeNotices -Recurse -Force }
    }
    # Bundle pinned static FFmpeg (GPLv3, Gyan.dev 6.1.1-essentials) next to the app
    # executable so live captions and 24-band FFT spectrum work without winget/PATH ffmpeg.
    $ffmpegCache = Join-Path $root 'target/ffmpeg-runtime-windows'
    & python "$PSScriptRoot/fetch-ffmpeg.py" --platform windows-x64 --dest $ffmpegCache
    if ($LASTEXITCODE -ne 0) { throw 'Failed to fetch Windows static FFmpeg.' }
    Copy-Item -LiteralPath (Join-Path $ffmpegCache 'ffmpeg.exe') -Destination (Join-Path $stage 'ffmpeg.exe')
    $ffmpegNotices = Join-Path $stage 'notices/ffmpeg'
    New-Item -ItemType Directory -Force $ffmpegNotices | Out-Null
    Copy-Item -Path (Join-Path $ffmpegCache 'notices/*') -Destination $ffmpegNotices -Recurse -Force
    $out = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force $out | Out-Null
    & $compiler "/DAppVersion=$version" "/DStageDir=$stage" "/DOutputDir=$out" "$PSScriptRoot/ci/windows-installer.iss"
    if ($LASTEXITCODE -ne 0) { throw 'Windows installer compilation failed.' }
    Write-Host "Installer: $out/Patina-$version-windows-x86_64-setup.exe"
} finally { Pop-Location }
