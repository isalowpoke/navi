# Navi

Compañera de foco para Windows. Un hada flotante que te dice **"¡Hey, escucha!"** cuando te quedas absorto, y te pregunta de vez en cuando si sigues enfocado o necesitas una pausa.

Escrita en Rust sobre Win32 puro (solo depende de `windows-sys`): ~200 KB de ejecutable y ~5 MB de memoria.

## Qué hace

- **Alarma por inactividad**: tras unos minutos sin teclado/mouse/control suena una campanita y aparece el hada; repite unas veces y luego asume que te fuiste. Al volver te pregunta qué pasó.
- **Check-ins**: cada ~35 min de uso activo pregunta "¿sigues enfocado?". Si estás cansado, te da una pausa corta.
- **Silencio automático**: no molesta mientras ves video, juegas en pantalla completa, presentas o estás en "no molestar". La música no la silencia. También puedes elegir programas que la callan mientras los usas (Configuración › Silencio).
- **Pausa manual** desde la bandeja o con `Ctrl+Alt+N`.
- **Respuesta con teclado**: `Ctrl+Shift` + flecha entra al globo del hada; luego `← →` y `Enter`.
- **Avisos en el globo**: al empezar una pausa, el hada lo dice en su globo y se cierra sola (o con un clic / `Ctrl+Shift` + flecha).
- Registro de eventos en `%APPDATA%\navi\events.csv` y resumen del día en el menú.

## Instalar

Descarga `Navi-Setup-<versión>.exe` desde la página de Releases del repositorio.

No pide permisos de administrador. Se instala en `%LOCALAPPDATA%\Navi` y ofrece iniciarse con Windows.

**Aviso de SmartScreen:** Navi todavía no está firmado digitalmente, así que Windows puede mostrar *Windows protegió tu PC*. Para continuar: *Más información* › *Ejecutar de todos modos*.

**Smart App Control:** si está activado (Seguridad de Windows › Control de aplicaciones y navegador), Windows no deja ejecutar programas sin firma y no hay botón para saltarlo. Por ahora la única opción es desactivarlo. Es una decisión de seguridad tuya; en versiones recientes de Windows se puede volver a activar desde el mismo lugar.

**Comprobar la descarga:** el hash debe coincidir con el `.sha256` publicado junto al instalador.

```
Get-FileHash .\Navi-Setup-<versión>.exe -Algorithm SHA256
```

**Actualizar:** ejecuta el instalador nuevo. Cierra Navi solo y conserva tu configuración.

**Desinstalar:** Configuración de Windows › Aplicaciones, o *Desinstalar Navi* en el menú Inicio. Pregunta si quieres borrar también la configuración y las estadísticas (`%APPDATA%\navi`); por defecto se conservan.

## Configuración

Clic en **⋯** en el globo del hada, *Configuración…* en el ícono de la bandeja, o abrir `navi.exe` otra vez:

- **General**: lugar en la pantalla, tiempos de la alarma y los check-ins, duración de la pausa, vista previa.
- **Mensajes** y **Botones**: todos los textos del hada (con `{min}`, `{n}`, `{max}`).
- **Sonido**: 6 sonidos integrados (por defecto, el de la hada elegida) o un `.wav` propio, con volumen.
- **Hada**: Navi (azul), Taya (amarilla), Tael (morado oscuro) o tu propia animación en PNG.

Todo se guarda en `%APPDATA%\navi\config.toml`, que también se puede editar a mano (*Recargar configuración*).

### Elegir hada

En **Configuración › Hada** puedes elegir entre las tres hadas de Navi:

- **Navi** (azul): la de siempre.
- **Taya** (amarilla): aletea más rápido y se mueve inquieta.
- **Tael** (morado oscuro): flota despacio, con un halo más amplio.

También puedes usar tu propia hada: haz un PNG con fondo transparente y pon los cuadros de la animación uno al lado del otro, todos cuadrados (por ejemplo, 8 cuadros de 128×128 → imagen de 1024×128). Elígelo aquí y ajusta los cuadros por segundo. Un PNG de un solo cuadro sirve como imagen fija.

En `config.toml` las claves son `fairy` (`navi`, `taya`, `tael` o `custom`), `fairy_png` (ruta del PNG) y `fairy_fps` (cuadros por segundo, de 1 a 60).

### Sonido

Los sonidos son originales y se sintetizan por código (sin archivos ni assets externos). Los presets de `sound_preset` son:

- `0` Campanita (Navi) · `1` Destello · `2` Gota · `3` Arpa suave · `4` Taya · `5` Tael.

Por defecto `sound_by_fairy = true`: Navi, Taya y Tael usan su propio sonido. Si lo pones en `false`, suena el preset indicado en `sound_preset`. En **Configuración › Sonido**, la primera opción del combo es **Sonido del hada**; elegir un preset concreto desactiva `sound_by_fairy`. Un `.wav` propio sigue teniendo prioridad.

## Compilar desde el código

Requiere Rust (toolchain MSVC) y las Build Tools de Visual Studio con C++.
`.cargo/config.toml` incrusta el manifiesto de Common Controls v6 (sin `build.rs`, porque Smart App Control bloquea los build scripts).

```
cargo test
cargo build --release
```

El ejecutable queda en `target\release\navi.exe`.

## Estructura

| Archivo | Qué hace |
|---|---|
| `src/engine.rs` | Máquina de estados pura (alarma, check-ins, pausas) + tests |
| `src/signals.rs` | Inactividad, gamepad, estado de Windows |
| `src/audio.rs` | Qué app suena y si eso cuenta como "viendo algo" |
| `src/fairy.rs` | Las hadas: color y estilo de movimiento |
| `src/sprite.rs` | PNG en tira de la hada propia (carga con WIC) |
| `src/overlay.rs` | El hada flotante (render propio con alfa por píxel) |
| `src/settings.rs` | Ventana de configuración |
| `src/tray.rs` | Ícono de bandeja y notificaciones |
| `src/config.rs` | Configuración |
| `src/main.rs` | Bucle de mensajes, hotkeys y menú |
