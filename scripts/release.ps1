<#
.SYNOPSIS
  Compila Navi y genera el instalador con Inno Setup 6.
.DESCRIPTION
  Corre las pruebas, compila en release, arma dist\Navi-Setup-<versión>.exe
  y escribe su hash SHA256. Uso: scripts\release.ps1 [-Sign]
#>
param([switch]$Sign)

$ErrorActionPreference = 'Stop'

# Raíz del repo (este script vive en scripts\).
$root = Split-Path $PSScriptRoot
Set-Location $root

# Ejecuta un comando nativo sin que su stderr se convierta en error con Stop.
function Invoke-Native([scriptblock]$Block) {
    $old = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        # A la consola, no al pipeline: si no, la salida se mezcla con el código devuelto.
        & $Block | Out-Host
        return $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $old
    }
}

Write-Host "Si el build falla con 'Acceso denegado', cierra Navi y vuelve a intentarlo."

# Versión: la primera línea `version = ...` de Cargo.toml.
$ver = $null
foreach ($line in Get-Content 'Cargo.toml') {
    if ($line -match '^version = (.+)') {
        $ver = $Matches[1].Trim().Trim('"')
        break
    }
}
if (-not $ver) { throw 'No pude leer la versión de Cargo.toml.' }
Write-Host "Versión: $ver"

Write-Host 'Pruebas...'
$code = Invoke-Native { cargo test }
if ($code -ne 0) { throw "cargo test falló (código $code)." }

Write-Host 'Compilando en release...'
$code = Invoke-Native { cargo build --release }
if ($code -ne 0) {
    throw "cargo build --release falló (código $code). Si fue por acceso denegado, cierra Navi y reintenta."
}

if (-not (Test-Path 'assets\navi.ico')) {
    throw 'Falta assets\navi.ico: crea el icono antes de generar el instalador.'
}

# ISCC.exe: PATH, instalación por usuario, o instalación para todo el equipo.
$iscc = $null
$cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
if ($cmd) { $iscc = $cmd.Source }
if (-not $iscc) {
    $candidates = @()
    if ($env:LOCALAPPDATA) { $candidates += Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe' }
    if (${env:ProgramFiles(x86)}) { $candidates += Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe' }
    if ($env:ProgramFiles) { $candidates += Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe' }
    foreach ($c in $candidates) {
        if (Test-Path $c) { $iscc = $c; break }
    }
}
if (-not $iscc) {
    throw 'No encontré ISCC.exe. Instala Inno Setup 6 con: winget install JRSoftware.InnoSetup'
}

Write-Host "Compilando el instalador con: $iscc"
$code = Invoke-Native { & $iscc "/DAppVersion=$ver" 'installer\navi.iss' }
if ($code -ne 0) { throw "Inno Setup falló (código $code)." }

$setup = "dist\Navi-Setup-$ver.exe"
if (-not (Test-Path $setup)) { throw "No se generó $setup." }

# Hash en minúsculas, con el formato de sha256sum: `<hash>  <archivo>`.
$hash = (Get-FileHash -Path $setup -Algorithm SHA256).Hash.ToLower()
"$hash  Navi-Setup-$ver.exe" | Set-Content -Path "$setup.sha256" -Encoding Ascii

if ($Sign) {
    Write-Warning 'La firma aún no está configurada; ver docs/RELEASE.md.'
}

Write-Host ''
Write-Host "Instalador: $((Resolve-Path $setup).Path)"
Write-Host "SHA256:     $hash"
