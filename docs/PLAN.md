# Navi Â· siguiente ronda (por fases)

## Contexto
La configuraciÃ³n ya funciona y el usuario confirmÃ³ que los cambios se aplican bien. Ahora pide:
- quitar las notificaciones de Windows que salen junto al globo;
- que Navi arranque con Windows y salude al entrar al sistema;
- elegir el hada (Navi azul, Taya amarilla, Tael morado oscuro) y poner un Ã­cono o animaciÃ³n propia, con una explicaciÃ³n breve de cÃ³mo hacerlo;
- sonidos para Taya y Tael;
- que los diÃ¡logos que Ã©l escriba pasen a ser los textos por defecto.

Decisiones del usuario:
- Bienvenida al iniciar sesiÃ³n **y** al desbloquear.
- AnimaciÃ³n propia = **PNG en tira de cuadros**.
- Arranque: **copiar `navi.exe` a una carpeta fija** (`%LOCALAPPDATA%\Navi`).

**Sonidos de Majora's Mask:** no los voy a descargar, copiar ni recrear nota por nota. Son audio con copyright de Nintendo, y el proyecto ya decidiÃ³ no usar sus assets. HarÃ© sonidos **originales** sintetizados con el carÃ¡cter de cada hada (Taya brillante e inquieta, Tael grave y suave). Si el usuario quiere usar un archivo suyo en su PC, ya existe la opciÃ³n "Archivo propio (.wav)"; ese archivo no se incluye en el cÃ³digo ni en el repo.

Se hace **una fase por vez**: al final de cada una compilo, pruebo, hago commit en `develop` y espero el visto bueno antes de seguir.

---

## CÃ³mo trabajamos: opencode escribe, Claude dirige
Desde la Fase 2, el cÃ³digo lo escribe **opencode** y Claude le da las especificaciones, revisa y hace commit.

opencode (v2.4+) usa un servicio compartido en segundo plano: la ventana de opencode que tienes abierta y `opencode run` se conectan al mismo servidor. Por eso cada instrucciÃ³n que mando aparece en tu sesiÃ³n y la ves en vivo.

1. **Enlazar la sesiÃ³n:** abres `opencode` en `C:\dev\vibe\navi` y escribes algo para que se cree la sesiÃ³n. Claude toma su ID con `opencode session list --format json`.
2. **Instruir:** un paso por mensaje, con `opencode run --session <id> "<especificaciÃ³n>"`. Cada especificaciÃ³n dice quÃ© archivos y funciones tocar, con quÃ© firmas y cÃ³mo debe comportarse. AdemÃ¡s repite siempre estas reglas:
   - solo `windows-sys`, sin crates nuevos;
   - seguir el estilo del cÃ³digo existente;
   - no cambiar los tiempos de prueba de tu `config.toml`;
   - **no hacer commit ni push**;
   - no usar audio ni assets de Nintendo.
3. **Permisos:** las escrituras las apruebas tÃº en la ventana de opencode. Si prefieres que no te pregunte, Claude usa `--auto`.
4. **Revisar:** despuÃ©s de cada paso, Claude lee el `git diff` y corre `cargo build --release` y `cargo test`. Si algo falla o no sigue la especificaciÃ³n, le manda la correcciÃ³n en la misma sesiÃ³n.
5. **Compactar cada 2 pasos:** cada vez que opencode termina 2 pasos (y Claude ya los revisÃ³), Claude le pide a opencode que compacte su sesiÃ³n con `opencode api POST /api/session/<id>/compact`, para que no crezca demasiado. La compactaciÃ³n se hace antes del siguiente mensaje. El mensaje que sigue repite las reglas, porque despuÃ©s de compactar podrÃ­a olvidarlas.
6. **Cerrar la fase:** Claude verifica en vivo (arranca Navi y toma capturas con PrintWindow), hace commit en `develop`, hace push y espera tu visto bueno.

---

## Fase 1 Â· Sin notificaciones de Windows + arranque + bienvenida âœ…
*Hecha por Claude antes de usar opencode (commit `ca5d70e`). Queda pendiente probar en vivo Win+L y la alarma.*

### 1a. Quitar las notificaciones de Windows
Hoy salen notificaciones (toasts) en estos casos:
- la alarma de inactividad (`engine.rs` â†’ `alarm_actions` emite `Action::Toast`);
- al arrancar ("Navi estÃ¡ aquÃ­");
- con avisos de config.toml (`main.rs:137` y `:556`);
- cuando un atajo no estÃ¡ disponible (`main.rs:316`);
- al recargar a mano (`main.rs:553`).

El check-in y la pausa ya no generan ninguna.

Cambios:
- **Quitar `Action::Toast`** del engine. La alarma queda solo con el globo y el sonido.
- Los demÃ¡s casos pasan al globo con `notice()` (`main.rs`):
  - arranque â†’ la bienvenida (1c);
  - avisos de config y atajo fallido â†’ globo "Revisa la configuraciÃ³n";
  - recarga manual â†’ "ConfiguraciÃ³n recargada".
- Quitar la opciÃ³n `toast` de la config y de la pestaÃ±a Sonido. El parser la sigue aceptando en silencio, por compatibilidad.
- Borrar `Tray::toast` y las banderas NIF_INFO de `src/tray.rs`. AsÃ­ ya no queda ningÃºn camino que muestre una notificaciÃ³n de Windows.
- Test: ninguna secuencia del engine produce un toast.

### 1b. Arrancar con Windows (`src/autostart.rs`)
- `install()` copia el exe actual a `%LOCALAPPDATA%\Navi\navi.exe` y escribe `HKCU\â€¦\Run\Navi` apuntando ahÃ­. Ese registro es lo que Windows muestra en ConfiguraciÃ³n â€º Aplicaciones de inicio.
- Al arrancar desde otra ruta (por ejemplo `target\release`), si el arranque estÃ¡ activo y la copia instalada es distinta, se actualiza la copia. La instancia Ãºnica garantiza que la copia no estÃ© corriendo en ese momento.
- `is_enabled()` compara el valor del registro con la ruta instalada.
- **Activado por defecto en el primer arranque**: si no existe `config.toml`, se instala. AdemÃ¡s hay un toggle "Iniciar con Windows" en la pestaÃ±a General. El Ã­tem del menÃº de la bandeja se mantiene.

### 1c. Bienvenida al entrar al sistema
- `WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION)` (feature `Win32_System_RemoteDesktop`). En `WM_WTSSESSION_CHANGE` con `WTS_SESSION_UNLOCK`/`WTS_SESSION_LOGON` se saluda.
- Al arrancar Navi tambiÃ©n se saluda, porque arrancar con Windows equivale a iniciar sesiÃ³n.
- El saludo es un `notice()` con sonido. Hay un mÃ­nimo de `welcome_gap_min = 30` min entre saludos para que no sea pesado.
- Config nueva:
  - `welcome = true`;
  - `welcome_gap_min`;
  - textos `msg_welcome_title` ("Â¡Hola de nuevo!") y `msg_welcome_body` ("Â¿En quÃ© nos enfocamos hoy?").
- En la ventana: toggle "Saludarme al entrar" en General y una fila "Bienvenida" en Mensajes.
- Al desbloquear, el engine ya trata el regreso. Si el globo "Â¡Volviste!" estÃ¡ visible, se le da prioridad y no se tapa con el saludo.

**VerificaciÃ³n fase 1:**
- `cargo test`.
- Arrancar y ver la bienvenida en el globo.
- Win+L y desbloquear: sale el saludo (o se respeta el mÃ­nimo de tiempo).
- Dejar que salte la alarma: sin notificaciÃ³n de Windows.
- Activar el arranque: existe `%LOCALAPPDATA%\Navi\navi.exe`, el valor Run apunta ahÃ­ y Navi aparece en Aplicaciones de inicio.
- Cerrar sesiÃ³n y volver a entrar.

---

## Fase 2 Â· Hadas (Navi, Taya, Tael) y animaciÃ³n propia âœ…
*El cÃ³digo lo escribiÃ³ opencode en 6 pasos y Claude lo revisÃ³ y probÃ³ (compactando cada 2 pasos). El PNG se carga con WIC usando GUIDs definidos a mano, porque windows-sys 0.101 no trae la feature `Win32_Graphics_Imaging`.*

### 2a. Temas de hada
- `enum Fairy { Navi, Taya, Tael, Custom }` en `src/fairy.rs` con un `Style`. Valores iniciales:

| Hada | Color | Aleteo | FlotaciÃ³n | Brillo | Destellos |
|---|---|---|---|---|---|
| Navi | azul (110,200,255) | normal | normal | normal | 3 |
| Taya | amarillo (255,214,90) | mÃ¡s rÃ¡pido | mÃ¡s inquieta | â€” | 4 |
| Tael | morado oscuro (110,60,170) | mÃ¡s lento | â€” | halo mÃ¡s grande y tenue | 2 |

  Los ajustes finos de cada estilo son a ojo.
- `overlay.rs`:
  - `draw_fairy` toma el `Style`, en vez del tinte fijo.
  - El borde del globo y la selecciÃ³n de botones usan el color del hada, suavizado con el `mix` que ya existe.
  - `Content` gana `fairy: Fairy`.
- El Ã­cono de la bandeja (`win::make_icon`) se dibuja con el color del hada elegida en estado activo. Los estados de pausa y silencio conservan su gris o morado.
- Config: `fairy = "navi" | "taya" | "tael" | "custom"`.

### 2b. AnimaciÃ³n propia (PNG en tira)
- `fairy_png = "C:\...\mi_hada.png"` y `fairy_fps = 12`.
- Formato: los cuadros van uno al lado del otro, cada cuadro es cuadrado (lado = alto de la imagen), N = ancho / alto, con transparencia. Un PNG de un solo cuadro sirve como imagen fija.
- Se carga con **WIC** (decodificador de Windows), sin dependencias nuevas:
  - `IWICImagingFactory` â†’ `CreateDecoderFromFilename` â†’ `GetFrame` â†’ `FormatConverter` a 32bppPBGRA â†’ `CopyPixels`.
  - Se usan vtables manuales, como en `audio.rs`, mÃ¡s la feature `Win32_Graphics_Imaging`.
  - Se escala una vez al tamaÃ±o del hada (~84 px lÃ³gicos por DPI) con bilineal y se guarda en el overlay.
- `draw_fairy` en modo Custom pega el cuadro actual (`phase Ã— fps`) con su alfa y mantiene la flotaciÃ³n suave. Si el PNG falla, se usa Navi y un globo avisa del error.

### 2c. PestaÃ±a nueva "Hada" en la configuraciÃ³n
- Tres tarjetas owner-draw (Navi Â· Taya Â· Tael), cada una con su color, mÃ¡s "Mi animaciÃ³n".
- Ruta del PNG con **Elegirâ€¦** / **Quitar**, y una caja para los FPS.
- BotÃ³n **Vista previa**, que reutiliza la vista previa actual.
- Texto breve de ayuda en la misma pestaÃ±a (tambiÃ©n va en el README):
  > *Para usar tu propia hada: haz un PNG con fondo transparente y pon los cuadros de la animaciÃ³n uno al lado del otro, todos cuadrados (por ejemplo, 8 cuadros de 128Ã—128 â†’ imagen de 1024Ã—128). ElÃ­gelo aquÃ­ y ajusta los cuadros por segundo. Un PNG de un solo cuadro sirve como imagen fija.*

**Mensajes a opencode (uno por paso):**
1. `src/fairy.rs`: `Fairy`, `Style` y la tabla de estilos. En config: `fairy`, `fairy_png` y `fairy_fps` (parse, `render` y tests).
2. `overlay.rs`: `draw_fairy` con `Style`, el borde y la selecciÃ³n del globo con el color del hada, y `Content.fairy`. En `main.rs`, pasar el hada de la config.
3. `win::make_icon` y `tray.rs`: Ã­cono de la bandeja con el color del hada.
4. Carga del PNG con WIC (feature `Win32_Graphics_Imaging`, vtables manuales como en `audio.rs`), escalado bilineal, cuadros por `fairy_fps` y, si falla, volver a Navi con un aviso.
5. `settings.rs`: pestaÃ±a "Hada" (tarjetas, Elegirâ€¦/Quitar, FPS, Vista previa, texto de ayuda) y README.

**VerificaciÃ³n fase 2:**
- Capturas del globo con cada hada, con PrintWindow.
- Probar un PNG en tira generado en `scratchpad`.
- Probar el aviso cuando el PNG estÃ¡ daÃ±ado.
- Revisar el color del Ã­cono de la bandeja.
- Medir la memoria con el PNG cargado (que siga en pocos MB).

---

## Fase 3 Â· Sonidos por hada + tus textos como predeterminados

### 3a. Sonidos originales por hada
- `sound.rs` gana 2 presets **originales**:
  - "Taya": arpegio corto y brillante con trino;
  - "Tael": dos notas graves suaves con vibrato.
- La lista queda: Campanita (Navi) Â· Taya Â· Tael Â· Destello Â· Gota Â· Arpa.
- OpciÃ³n "Sonido del hada" (default): suena el del hada elegida. Si el usuario elige otro preset o un `.wav`, se usa ese.

### 3b. Tus diÃ¡logos como predeterminados
- Cuando el usuario diga que sus textos estÃ¡n listos, se leen de su `config.toml` y se copian a la tabla `texts!` de `engine.rs`. Desde entonces "Restablecer" y las instalaciones nuevas usan sus textos.
- Se actualiza el test de ida y vuelta.
- Mientras tanto, lo que escriba en la pestaÃ±a Mensajes/Botones ya es lo que Navi usa.

**Mensajes a opencode (uno por paso):**
1. `sound.rs`: presets originales "Taya" y "Tael", sintetizados por cÃ³digo. Se describe la forma del sonido (notas, duraciÃ³n, envolvente), no se pide imitar ningÃºn juego.
2. Config y `settings.rs`: opciÃ³n "Sonido del hada" como default, resuelta segÃºn `fairy`.
3. Solo cuando tÃº lo digas: copiar tus textos de `config.toml` a `texts!` en `engine.rs` y actualizar el test de ida y vuelta. Claude le pasa a opencode los textos exactos.

**VerificaciÃ³n fase 3:**
- â–¶ Probar cada sonido.
- Cambiar de hada y oÃ­r su sonido en la vista previa.
- "Restablecer" en Mensajes devuelve sus textos.
- `cargo test`.

---

## Archivos principales
- `src/engine.rs`: quitar Toast; textos de bienvenida; despuÃ©s, los defaults del usuario.
- `src/main.rs`: `notice()` en lugar de `toast()`; registro WTS; bienvenida; primer arranque.
- `src/tray.rs`: quitar los toasts; Ã­cono con el color del hada.
- `src/autostart.rs`: instalar en `%LOCALAPPDATA%\Navi`.
- `src/config.rs`: `welcome*`, `fairy*`, quitar `toast`; `render()` y sus tests.
- `src/settings.rs`: toggles nuevos, fila de bienvenida, pestaÃ±a Hada.
- `src/overlay.rs`: `Style` del hada y cuadros del PNG.
- Nuevo `src/fairy.rs`: estilos y carga del PNG con WIC.
- `src/sound.rs`: presets de Taya y Tael.
- `Cargo.toml`: features `Win32_System_RemoteDesktop` y `Win32_Graphics_Imaging`.
- README.

Los tiempos de prueba del usuario no se tocan.
