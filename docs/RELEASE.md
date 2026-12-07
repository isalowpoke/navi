# Publicar una versión

## Checklist

1. Subir `version` en `Cargo.toml` (y hacer commit).
2. Cerrar Navi y ejecutar `scripts\release.ps1`.
3. Probar el instalador: instalar, actualizar encima con Navi abierto y desinstalar.
4. Merge de `develop` a `main`.
5. `git tag vX.Y.Z` y `git push --tags`.
6. `gh release create vX.Y.Z dist\Navi-Setup-X.Y.Z.exe dist\Navi-Setup-X.Y.Z.exe.sha256 --title Navi X.Y.Z --notes-file <notas>`

## Requisitos

- Rust (toolchain MSVC) y las Build Tools de Visual Studio con C++.
- Inno Setup 6: `winget install JRSoftware.InnoSetup`.

## Firmar en el futuro

Hoy se publica sin firma: SmartScreen advierte y Smart App Control bloquea.

Opciones:

- **Microsoft Store:** registro gratis para individuos. Se sube como MSIX y Microsoft lo firma. Habría que revisar el autoarranque, porque en MSIX se usa `StartupTask` en vez de la clave `Run`.
- **Certificado de firma de código de una CA** (Certum, Sectigo…): requiere verificación de identidad y tiene costo anual.
- **Azure Artifact Signing:** por ahora solo para individuos de EE. UU. o Canadá.

Para activarla:

- definir `SignTool` en Inno (`[Setup] SignTool=...`) para firmar el instalador y el desinstalador;
- firmar `target\release\navi.exe` antes de ISCC;
- implementar `-Sign` en `release.ps1`.
