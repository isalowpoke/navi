# Navi

Compañera de foco para Windows. Un hada flotante que te dice **"¡Hey, escucha!"** cuando te quedas absorto, y te pregunta de vez en cuando si sigues enfocado o necesitas una pausa.

Escrita en Rust sobre Win32 puro (solo depende de `windows-sys`): ~200 KB de ejecutable y ~5 MB de memoria.

## Qué hace

- **Alarma por inactividad**: tras unos minutos sin teclado/mouse/control suena una campanita y aparece el hada; repite unas veces y luego asume que te fuiste. Al volver te pregunta qué pasó.
- **Check-ins**: cada ~35 min de uso activo pregunta "¿sigues enfocado?". Si estás cansado, te da una pausa corta.
- **Silencio automático**: no molesta mientras ves video, juegas en pantalla completa, presentas o estás en "no molestar". La música no la silencia.
- **Pausa manual** desde la bandeja o con `Ctrl+Alt+N`.
- **Respuesta con teclado**: `Ctrl+Shift` + flecha entra al globo del hada; luego `← →` y `Enter`.
- **Avisos en el globo**: al empezar una pausa, el hada lo dice en su globo y se cierra sola (o con un clic / `Ctrl+Shift` + flecha).
- Registro de eventos en `%APPDATA%\navi\events.csv` y resumen del día en el menú.

## Configuración

`%APPDATA%\navi\config.toml` (se crea comentado en el primer arranque). Desde el ícono de la bandeja: *Abrir configuración* / *Recargar configuración*.

## Compilar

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
| `src/overlay.rs` | El hada flotante (render propio con alfa por píxel) |
| `src/settings.rs` | Ventana de configuración |
| `src/tray.rs` | Ícono de bandeja y notificaciones |
| `src/config.rs` | Configuración |
| `src/main.rs` | Bucle de mensajes, hotkeys y menú |
