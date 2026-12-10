param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("pack", "bundle")]
    [string]$Mode,

    [Parameter(Mandatory = $true)]
    [string]$Tag,

    [Parameter(Mandatory = $true)]
    [string]$OutFile,

    [string]$BinaryPath,

    [ValidateSet("x64", "arm64")]
    [string]$Arch,

    [string]$InputDir
)

$ErrorActionPreference = "Stop"

function Resolve-MsixVersion([string]$RawTag) {
    $clean = ($RawTag -replace '^v', '') -split '-' | Select-Object -First 1
    $parts = $clean.Split('.')
    while ($parts.Count -lt 3) {
        $parts += "0"
    }
    return "$($parts[0]).$($parts[1]).$($parts[2]).0"
}

function Find-SdkTool([string]$ToolName) {
    $kitsBin = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    $candidates = Get-ChildItem -Path $kitsBin -Filter $ToolName -Recurse -ErrorAction SilentlyContinue |
        Where-Object { $_.FullName -match '\\x64\\' } |
        Sort-Object FullName -Descending
    if (-not $candidates) {
        throw "Could not find $ToolName under $kitsBin"
    }
    return $candidates[0].FullName
}

$msixVersion = Resolve-MsixVersion -RawTag $Tag
$makeAppx = Find-SdkTool -ToolName "makeappx.exe"
$outParent = Split-Path -Parent $OutFile
if ($outParent) {
    New-Item -ItemType Directory -Force -Path $outParent | Out-Null
}

if ($Mode -eq "pack") {
    if (-not $BinaryPath -or -not $Arch) {
        throw "-BinaryPath and -Arch are required when -Mode is 'pack'."
    }
    $makePri = Find-SdkTool -ToolName "makepri.exe"
    $msixRoot = $PSScriptRoot
    $workRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("rustdlna-msix-" + [System.Guid]::NewGuid().ToString("N"))
    $staging = Join-Path $workRoot "staging"
    New-Item -ItemType Directory -Force -Path (Join-Path $staging "assets") | Out-Null

    try {
        Copy-Item -Path $BinaryPath -Destination (Join-Path $staging "rustdlna.exe") -Force
        Copy-Item -Path (Join-Path $msixRoot "assets\*.png") -Destination (Join-Path $staging "assets") -Force

        $manifestTemplate = Get-Content -Raw -Encoding UTF8 (Join-Path $msixRoot "AppxManifest.xml.in")
        $manifestXml = $manifestTemplate.Replace("@MSIX_VERSION@", $msixVersion).Replace("@ARCH@", $Arch)
        $manifestPath = Join-Path $staging "AppxManifest.xml"
        [System.IO.File]::WriteAllText($manifestPath, $manifestXml, (New-Object System.Text.UTF8Encoding($false)))

        $priConfig = Join-Path $workRoot "priconfig.xml"
        $priOut = Join-Path $staging "resources.pri"
        & $makePri createconfig /cf $priConfig /dq en-US /o
        if ($LASTEXITCODE -ne 0) { throw "makepri createconfig failed with exit code $LASTEXITCODE" }

        & $makePri new /pr $staging /cf $priConfig /mn $manifestPath /of $priOut /o
        if ($LASTEXITCODE -ne 0) { throw "makepri new failed with exit code $LASTEXITCODE" }

        & $makeAppx pack /v /h sha256 /d $staging /p $OutFile /o
        if ($LASTEXITCODE -ne 0) { throw "makeappx pack failed with exit code $LASTEXITCODE" }
    }
    finally {
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $workRoot
    }
}
elseif ($Mode -eq "bundle") {
    if (-not $InputDir) {
        throw "-InputDir is required when -Mode is 'bundle'."
    }
    & $makeAppx bundle /v /bv $msixVersion /d $InputDir /p $OutFile /o
    if ($LASTEXITCODE -ne 0) { throw "makeappx bundle failed with exit code $LASTEXITCODE" }
}
