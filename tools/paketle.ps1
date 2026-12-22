# Yayin paketlerini uretir: NSIS kurulum dosyasi ve tasinabilir zip.
# Rust, derleyen bilgisayarin klasor yollarini (kullanici adiyla) exe'ye yazar;
# --remap-path-prefix bunlari notr adlarla degistirir, sonunda da denetlenir.
# Kullanim (proje kokunden): powershell -ExecutionPolicy Bypass -File araclar\paketle.ps1
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

& cargo test --workspace --locked
if ($LASTEXITCODE -ne 0) { throw "testler basarisiz ($LASTEXITCODE)" }
$python = if (Get-Command py -ErrorAction SilentlyContinue) { 'py' } else { 'python' }
& $python araclar\lisans_uret.py --denetle
if ($LASTEXITCODE -ne 0) { throw "lisans dosyalari guncel degil ($LASTEXITCODE)" }

$surum = (Get-Content src-tauri\tauri.conf.json -Raw -Encoding UTF8 | ConvertFrom-Json).version
$cargoEv = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
$rustEv = (& rustc --print sysroot).Trim()
$ayrac = [string][char]0x1f
$oncekiBayraklar = $env:CARGO_ENCODED_RUSTFLAGS
# Sonraki eslesme oncekini ezer: genelden ozele dogru sirali.
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=ev"
    "--remap-path-prefix=$rustEv=rust"
    "--remap-path-prefix=$cargoEv=cargo"
    "--remap-path-prefix=$((Get-Location).Path)=corexv2fan"
) -join $ayrac
try {
    & cargo tauri build -- --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo tauri build basarisiz ($LASTEXITCODE)" }
} finally {
    # Onceden tanimli degilse $null atamak degiskeni siler.
    $env:CARGO_ENCODED_RUSTFLAGS = $oncekiBayraklar
}

$exe = 'target\release\CoreXV2Fan.exe'
$bayt = [IO.File]::ReadAllBytes((Resolve-Path $exe).Path)
foreach ($kodlama in 'iso-8859-1', 'utf-16') {
    $metin = [Text.Encoding]::GetEncoding($kodlama).GetString($bayt)
    if ($metin.IndexOf("\$env:USERNAME\", [StringComparison]::OrdinalIgnoreCase) -ge 0) {
        throw "exe icinde kullanici adi iceren bir yol kaldi ($kodlama)"
    }
}

$klasor = "target\portable\CoreXV2Fan_$surum"
if (Test-Path $klasor) { Remove-Item $klasor -Recurse -Force -Confirm:$false }
New-Item -ItemType Directory -Force $klasor | Out-Null
Copy-Item $exe, THIRD_PARTY.md, THIRD_PARTY_LICENSES.txt $klasor
Copy-Item LICENSE "$klasor\LICENSE.txt"
New-Item -ItemType Directory -Force dist | Out-Null
Compress-Archive $klasor "dist\CoreXV2Fan_${surum}_portable.zip" -Force

$kurulum = "target\release\bundle\nsis\CoreXV2Fan_${surum}_x64-setup.exe"
Get-Item $kurulum, "dist\CoreXV2Fan_${surum}_portable.zip" |
    ForEach-Object { '{0}  {1:N2} MB  SHA256 {2}' -f $_.Name, ($_.Length / 1MB), (Get-FileHash $_.FullName).Hash }
