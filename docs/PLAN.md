# Navi · siguiente ronda (por fases)

## Contexto
La configuración ya funciona y el usuario confirmó que los cambios se aplican bien. Ahora pide:
- quitar las notificaciones de Windows que salen junto al globo;
- que Navi arranque con Windows y salude al entrar al sistema;
- elegir el hada (Navi azul, Taya amarilla, Tael morado oscuro) y poner un ícono o animación propia, con una explicación breve de cómo hacerlo;
- sonidos para Taya y Tael;
- que los diálogos que él escriba pasen a ser los textos por defecto.

Decisiones del usuario:
- Bienvenida al iniciar sesión **y** al desbloquear.
- Animación propia = **PNG en tira de cuadros**.
- Arranque: **copiar `navi.exe` a una carpeta fija** (`%LOCALAPPDATA%\Navi`).

**Sonidos de Majora's Mask:** no los voy a descargar, copiar ni recrear nota por nota. Son audio con copyright de Nintendo, y el proyecto ya decidió no usar sus assets. Haré sonidos **originales** sintetizados con el carácter de cada hada (Taya brillante e inquieta, Tael grave y suave). Si el usuario quiere usar un archivo suyo en su PC, ya existe la opción "Archivo propio (.wav)"; ese archivo no se incluye en el código ni en el repo.

Se hace **una fase por vez**: al final de cada una compilo, pruebo, hago commit en `develop` y espero el visto bueno antes de seguir.

---

## Fase 1 · Sin notificaciones de Windows + arranque + bienvenida

### 1a. Quitar las notificaciones de Windows
Hoy salen notificaciones (toasts) en estos casos:
- la alarma de inactividad (`engine.rs` → `alarm_actions` emite `Action::Toast`);
- al arrancar ("Navi está aquí");
- con avisos de config.toml (`main.rs:137` y `:556`);
- cuando un atajo no está disponible (`main.rs:316`);
- al recargar a mano (`main.rs:553`).

El check-in y la pausa ya no generan ninguna.

Cambios:
- **Quitar `Action::Toast`** del engine. La alarma queda solo con el globo y el sonido.
- Los demás casos pasan al globo con `notice()` (`main.rs`):
  - arranque → la bienvenida (1c);
  - avisos de config y atajo fallido → globo "Revisa la configuración";
  - recarga manual → "Configuración recargada".
- Quitar la opción `toast` de la config y de la pestaña Sonido. El parser la sigue aceptando en silencio, por compatibilidad.
- Borrar `Tray::toast` y las banderas NIF_INFO de `src/tray.rs`. Así ya no queda ningún camino que muestre una notificación de Windows.
- Test: ninguna secuencia del engine produce un toast.

### 1b. Arrancar con Windows (`src/autostart.rs`)
- `install()` copia el exe actual a `%LOCALAPPDATA%\Navi\navi.exe` y escribe `HKCU\…\Run\Navi` apuntando ahí. Ese registro es lo que Windows muestra en Configuración › Aplicaciones de inicio.
- Al arrancar desde otra ruta (por ejemplo `target\release`), si el arranque está activo y la copia instalada es distinta, se actualiza la copia. La instancia única garantiza que la copia no esté corriendo en ese momento.
- `is_enabled()` compara el valor del registro con la ruta instalada.
- **Activado por defecto en el primer arranque**: si no existe `config.toml`, se instala. Además hay un toggle "Iniciar con Windows" en la pestaña General. El ítem del menú de la bandeja se mantiene.

### 1c. Bienvenida al entrar al sistema
- `WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)` (feature `Win32_System_RemoteDesktop`). En `WM_WTSSESSION_CHANGE` con `WTS_SESSION_UNLOCK`/`WTS_SESSION_LOGON` se saluda.
- Al arrancar Navi también se saluda, porque arrancar con Windows equivale a iniciar sesión.
- El saludo es un `notice()` con sonido. Hay un mínimo de `welcome_gap_min = 30` min entre saludos para que no sea pesado.
- Config nueva:
  - `welcome = true`;
  - `welcome_gap_min`;
  - textos `msg_welcome_title` ("¡Hola de nuevo!") y `msg_welcome_body` ("¿En qué nos enfocamos hoy?").
- En la ventana: toggle "Saludarme al entrar" en General y una fila "Bienvenida" en Mensajes.
- Al desbloquear, el engine ya trata el regreso. Si el globo "¡Volviste!" está visible, se le da prioridad y no se tapa con el saludo.

**Verificación fase 1:**
- `cargo test`.
- Arrancar y ver la bienvenida en el globo.
- Win+L y desbloquear: sale el saludo (o se respeta el mínimo de tiempo).
- Dejar que salte la alarma: sin notificación de Windows.
- Activar el arranque: existe `%LOCALAPPDATA%\Navi\navi.exe`, el valor Run apunta ahí y Navi aparece en Aplicaciones de inicio.
- Cerrar sesión y volver a entrar.

---

## Fase 2 · Hadas (Navi, Taya, Tael) y animación propia

### 2a. Temas de hada
- `enum Fairy { Navi, Taya, Tael, Custom }` en `src/fairy.rs` con un `Style`. Valores iniciales:

| Hada | Color | Aleteo | Flotación | Brillo | Destellos |
|---|---|---|---|---|---|
| Navi | azul (110,200,255) | normal | normal | normal | 3 |
| Taya | amarillo (255,214,90) | más rápido | más inquieta | — | 4 |
| Tael | morado oscuro (110,60,170) | más lento | — | halo más grande y tenue | 2 |

  Los ajustes finos de cada estilo son a ojo.
- `overlay.rs`:
  - `draw_fairy` toma el `Style`, en vez del tinte fijo.
  - El borde del globo y la selección de botones usan el color del hada, suavizado con el `mix` que ya existe.
  - `Content` gana `fairy: Fairy`.
- El ícono de la bandeja (`win::make_icon`) se dibuja con el color del hada elegida en estado activo. Los estados de pausa y silencio conservan su gris o morado.
- Config: `fairy = "navi" | "taya" | "tael" | "custom"`.

### 2b. Animación propia (PNG en tira)
- `fairy_png = "C:\...\mi_hada.png"` y `fairy_fps = 12`.
- Formato: los cuadros van uno al lado del otro, cada cuadro es cuadrado (lado = alto de la imagen), N = ancho / alto, con transparencia. Un PNG de un solo cuadro sirve como imagen fija.
- Se carga con **WIC** (decodificador de Windows), sin dependencias nuevas:
  - `IWICImagingFactory` → `CreateDecoderFromFilename` → `GetFrame` → `FormatConverter` a 32bppPBGRA → `CopyPixels`.
  - Se usan vtables manuales, como en `audio.rs`, más la feature `Win32_Graphics_Imaging`.
  - Se escala una vez al tamaño del hada (~84 px lógicos por DPI) con bilineal y se guarda en el overlay.
- `draw_fairy` en modo Custom pega el cuadro actual (`phase × fps`) con su alfa y mantiene la flotación suave. Si el PNG falla, se usa Navi y un globo avisa del error.

### 2c. Pestaña nueva "Hada" en la configuración
- Tres tarjetas owner-draw (Navi · Taya · Tael), cada una con su color, más "Mi animación".
- Ruta del PNG con **Elegir…** / **Quitar**, y una caja para los FPS.
- Botón **Vista previa**, que reutiliza la vista previa actual.
- Texto breve de ayuda en la misma pestaña (también va en el README):
  > *Para usar tu propia hada: haz un PNG con fondo transparente y pon los cuadros de la animación uno al lado del otro, todos cuadrados (por ejemplo, 8 cuadros de 128×128 → imagen de 1024×128). Elígelo aquí y ajusta los cuadros por segundo. Un PNG de un solo cuadro sirve como imagen fija.*

**Verificación fase 2:**
- Capturas del globo con cada hada, con PrintWindow.
- Probar un PNG en tira generado en `scratchpad`.
- Probar el aviso cuando el PNG está dañado.
- Revisar el color del ícono de la bandeja.
- Medir la memoria con el PNG cargado (que siga en pocos MB).

---

## Fase 3 · Sonidos por hada + tus textos como predeterminados

### 3a. Sonidos originales por hada
- `sound.rs` gana 2 presets **originales**:
  - "Taya": arpegio corto y brillante con trino;
  - "Tael": dos notas graves suaves con vibrato.
- La lista queda: Campanita (Navi) · Taya · Tael · Destello · Gota · Arpa.
- Opción "Sonido del hada" (default): suena el del hada elegida. Si el usuario elige otro preset o un `.wav`, se usa ese.

### 3b. Tus diálogos como predeterminados
- Cuando el usuario diga que sus textos están listos, se leen de su `config.toml` y se copian a la tabla `texts!` de `engine.rs`. Desde entonces "Restablecer" y las instalaciones nuevas usan sus textos.
- Se actualiza el test de ida y vuelta.
- Mientras tanto, lo que escriba en la pestaña Mensajes/Botones ya es lo que Navi usa.

**Verificación fase 3:**
- ▶ Probar cada sonido.
- Cambiar de hada y oír su sonido en la vista previa.
- "Restablecer" en Mensajes devuelve sus textos.
- `cargo test`.

---

## Archivos principales
- `src/engine.rs`: quitar Toast; textos de bienvenida; después, los defaults del usuario.
- `src/main.rs`: `notice()` en lugar de `toast()`; registro WTS; bienvenida; primer arranque.
- `src/tray.rs`: quitar los toasts; ícono con el color del hada.
- `src/autostart.rs`: instalar en `%LOCALAPPDATA%\Navi`.
- `src/config.rs`: `welcome*`, `fairy*`, quitar `toast`; `render()` y sus tests.
- `src/settings.rs`: toggles nuevos, fila de bienvenida, pestaña Hada.
- `src/overlay.rs`: `Style` del hada y cuadros del PNG.
- Nuevo `src/fairy.rs`: estilos y carga del PNG con WIC.
- `src/sound.rs`: presets de Taya y Tael.
- `Cargo.toml`: features `Win32_System_RemoteDesktop` y `Win32_Graphics_Imaging`.
- README.

Los tiempos de prueba del usuario no se tocan.
