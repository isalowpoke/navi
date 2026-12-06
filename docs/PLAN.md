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

## Cómo trabajamos: opencode escribe, Claude dirige
Desde la Fase 2, el código lo escribe **opencode** y Claude le da las especificaciones, revisa y hace commit.

opencode (v2.4+) usa un servicio compartido en segundo plano: la ventana de opencode que tienes abierta y `opencode run` se conectan al mismo servidor. Por eso cada instrucción que mando aparece en tu sesión y la ves en vivo.

1. **Enlazar la sesión:** abres `opencode` en `C:\dev\vibe\navi` y escribes algo para que se cree la sesión. Claude toma su ID con `opencode session list --format json`.
2. **Instruir:** un paso por mensaje, con `opencode run --session <id> "<especificación>"`. Cada especificación dice qué archivos y funciones tocar, con qué firmas y cómo debe comportarse. Además repite siempre estas reglas:
   - solo `windows-sys`, sin crates nuevos;
   - seguir el estilo del código existente;
   - no cambiar los tiempos de prueba de tu `config.toml`;
   - **no hacer commit ni push**;
   - no usar audio ni assets de Nintendo.
3. **Permisos:** las escrituras las apruebas tú en la ventana de opencode. Si prefieres que no te pregunte, Claude usa `--auto`.
4. **Revisar:** después de cada paso, Claude lee el `git diff` y corre `cargo build --release` y `cargo test`. Si algo falla o no sigue la especificación, le manda la corrección en la misma sesión.
5. **Compactar cada 2 pasos:** cada vez que opencode termina 2 pasos (y Claude ya los revisó), Claude le pide a opencode que compacte su sesión con `opencode api POST /api/session/<id>/compact`, para que no crezca demasiado. La compactación se hace antes del siguiente mensaje. El mensaje que sigue repite las reglas, porque después de compactar podría olvidarlas.
6. **Cerrar la fase:** Claude verifica en vivo (arranca Navi y toma capturas con PrintWindow), hace commit en `develop`, hace push y espera tu visto bueno.

---

## Fase 1 · Sin notificaciones de Windows + arranque + bienvenida ✅
*Hecha por Claude antes de usar opencode (commit `ca5d70e`). Queda pendiente probar en vivo Win+L y la alarma.*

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

## Fase 2 · Hadas (Navi, Taya, Tael) y animación propia ✅
*El código lo escribió opencode en 6 pasos y Claude lo revisó y probó (compactando cada 2 pasos). El PNG se carga con WIC usando GUIDs definidos a mano, porque windows-sys 0.101 no trae la feature `Win32_Graphics_Imaging`.*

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

**Mensajes a opencode (uno por paso):**
1. `src/fairy.rs`: `Fairy`, `Style` y la tabla de estilos. En config: `fairy`, `fairy_png` y `fairy_fps` (parse, `render` y tests).
2. `overlay.rs`: `draw_fairy` con `Style`, el borde y la selección del globo con el color del hada, y `Content.fairy`. En `main.rs`, pasar el hada de la config.
3. `win::make_icon` y `tray.rs`: ícono de la bandeja con el color del hada.
4. Carga del PNG con WIC (feature `Win32_Graphics_Imaging`, vtables manuales como en `audio.rs`), escalado bilineal, cuadros por `fairy_fps` y, si falla, volver a Navi con un aviso.
5. `settings.rs`: pestaña "Hada" (tarjetas, Elegir…/Quitar, FPS, Vista previa, texto de ayuda) y README.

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

**Mensajes a opencode (uno por paso):**
1. `sound.rs`: presets originales "Taya" y "Tael", sintetizados por código. Se describe la forma del sonido (notas, duración, envolvente), no se pide imitar ningún juego.
2. Config y `settings.rs`: opción "Sonido del hada" como default, resuelta según `fairy`.
3. Solo cuando tú lo digas: copiar tus textos de `config.toml` a `texts!` en `engine.rs` y actualizar el test de ida y vuelta. Claude le pasa a opencode los textos exactos.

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
