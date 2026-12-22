# Builds the release packages: the NSIS installer and the portable zip.
# Rust writes the folder paths of the computer that compiles (with the user name) into the exe;
# --remap-path-prefix replaces them with neutral names, and the exe is checked at the end.
# Usage (from the project root): powershell -ExecutionPolicy Bypass -File tools\package.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

& cargo test --workspace --locked
if ($LASTEXITCODE -ne 0) { throw "the tests failed ($LASTEXITCODE)" }
$python = if (Get-Command py -ErrorAction SilentlyContinue) { 'py' } else { 'python' }
& $python tools\make_licenses.py --check
if ($LASTEXITCODE -ne 0) { throw "the license file is not up to date ($LASTEXITCODE)" }

$version = (Get-Content src-tauri\tauri.conf.json -Raw -Encoding UTF8 | ConvertFrom-Json).version
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$rustHome = (& rustc --print sysroot).Trim()
$separator = [string][char]0x1f
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
# A later match wins over an earlier one: ordered from general to specific.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=home"
    "--remap-path-prefix=$rustHome=rust"
    "--remap-path-prefix=$cargoHome=cargo"
    "--remap-path-prefix=$((Get-Location).Path)=corexv2fan"
) -join $separator
try {
    & cargo tauri build -- --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo tauri build failed ($LASTEXITCODE)" }
} finally {
    # If it was not defined before, assigning $null removes the variable.
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
}

$exe = 'target\release\CoreXV2Fan.exe'
$bytes = [IO.File]::ReadAllBytes((Resolve-Path $exe).Path)
foreach ($encoding in 'iso-8859-1', 'utf-16') {
    $text = [Text.Encoding]::GetEncoding($encoding).GetString($bytes)
    if ($text.IndexOf("\$env:USERNAME\", [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "a path with the user name is left in the exe ($encoding)"
    }
}

$folder = "target\portable\CoreXV2Fan_$version"
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force -Confirm:$false }
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item $exe, THIRD_PARTY.md, THIRD_PARTY_LICENSES.txt $folder
Copy-Item LICENSE "$folder\LICENSE.txt"
New-Item -ItemType Directory -Force dist | Out-Null
Compress-Archive $folder "dist\CoreXV2Fan_${version}_portable.zip" -Force

$installer = "target\release\bundle\nsis\CoreXV2Fan_${version}_x64-setup.exe"
Get-Item $installer, "dist\CoreXV2Fan_${version}_portable.zip" |
    ForEach-Object { '{0}  {1:N2} MB  SHA256 {2}' -f $_.Name, ($_.Length / 1MB), (Get-FileHash $_.FullName).Hash }
