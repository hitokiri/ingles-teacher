# Seguridad — ingles-teacher

Revisión de seguridad del proyecto: dependencias, superficie de ataque y decisiones de privacidad.
Última revisión: 2026-12-20 (scoring, prosodia, TTS de referencia y playback de la toma).

---

## 1. Dependencias

Se audian con `npm run security:audit`, que combina dos fuentes:

| Origen | Qué revisa | Resultado (2026-12-20) |
|---|---|---|
| `npm audit` | dependencias de JavaScript | 0 vulnerabilidades |
| OSV (crates.io) | dependencias de Rust (`Cargo.lock`) | 477 paquetes, 0 vulnerabilidades |

El script sale con código 1 si encuentra algo, así se puede usar en CI.

**Dependencias de terceros que entran al proyecto** (todas con auditoría limpia al día de hoy):

| Crate / paquete | Para qué | Riesgo |
|---|---|---|
| `tauri` 2.13 | ventana + comandos | bajo, muy usado; requiere mantener al día |
| `cpal` 0.15 | captura de audio | bajo; solo acceso de lectura al micrófono |
| `whisper-rs` | STT local (whisper.cpp con Metal) | bajo: inferencia local; los modelos los baja la app con SHA-256 |
| `reqwest` | descarga de modelos | bajo: solo HTTPS hacia el catálogo de modelos |
| `sha2` | verificación de las descargas | ninguno (cálculo puro) |
| `base64` | la propia toma como WAV en base64 | ninguno (cálculo puro, solo memoria) |
| `serde` / `serde_json` | serialización | bajo |
| `tauri-plugin-store` | preferencias | bajo |
| React / Vite / Playwright | frontend y pruebas | bajo |

Cuando se integren **sherpa-onnx** (streaming/conversación) y **llama.cpp** (LLM) hay que volver a auditar: son
dependencias nativas más grandes y con binarios precompilados.

---

## 2. Superficie de ataque

```
[Micrófono] → Rust (cpal) → memoria → [eventos] → WebView (React)
                                  ↓
                        comandos Tauri (invoke)
```

### 2.1 Content Security Policy

`tauri.conf.json` define una CSP estricta: solo `self`, sin `unsafe-eval`, sin iframes,
sin conexiones externas. En desarrollo (`devCsp`) se permite `localhost:5173` para el HMR.

### 2.2 Permisos (capabilities)

`src-tauri/capabilities/default.json` solo concede `core:event:allow-listen` y
`core:event:allow-unlisten`. La ventana **no** tiene acceso a archivos, dialogos,
portapapeles ni enlaces. Los comandos propios no requieren permisos extra.

### 2.3 Comandos expuestos al frontend

| Comando | Qué hace | Riesgo |
|---|---|---|
| `health` | versión y estado de motores | ninguno (solo lectura) |
| `start_listening` | abre el micrófono (el elegido en configuración o el default) | medio: solo se ejecuta con acción explícita del usuario |
| `stop_listening` | cierra el micrófono | ninguno |
| `list_input_devices` | lista los micrófonos del sistema | ninguno (solo lectura del host de audio) |
| `audio_state` | consulta si se está escuchando | ninguno |
| `recorded_seconds` | duración de la última toma | ninguno (solo lectura) |
| `list_models` | catálogo de modelos | ninguno |
| `download_model` | descarga un modelo con SHA-256 | medio: red opt-in del usuario, SHA verificado |
| `cancel_download` | cancela una descarga | ninguno |
| `select_model` | marca modelo activo | ninguno |
| `delete_model` | borra un modelo de disco | bajo: solo borra dentro de `<app_data_dir>/models` |
| `transcribe_last` | transcribe la última toma | ninguno: audio solo en memoria |
| `score_pronunciation` | compara fonemas objetivo vs oído | ninguno (cálculo puro) |
| `analyze_prosody` | entonación y ritmo de la última toma | ninguno (cálculo puro en memoria) |
| `alignment_status` | si el modelo de alineación está instalado y dónde | ninguno (solo lectura del directorio de modelos) |
| `align_pronunciation` | alinea la última toma con el objetivo, letra a letra (MMS-FA local) | ninguno: audio solo en memoria; el grafo (1.2 GB) lo coloca el usuario a mano, la app nunca lo descarga |
| `speak_reference` | pronuncia la palabra modelo con la síntesis local | bajo: ejecuta `/usr/bin/say` con texto saneado y voz/ritmo validados contra la lista del sistema (sin shell, sin red) |
| `list_tts_voices` | voces inglesas del sistema para la configuración | ninguno (lee `say -v ?`, solo lectura) |
| `get_last_recording` | la última toma como WAV en base64 | ninguno: solo memoria, sin disco |

Regla: todo comando nuevo que toque disco, red o modelos debe pasar por esta tabla y
justificarse aquí.

### 2.4 Secretos

- `OPENAI_API_KEY` **nunca** va al repositorio: `.gitignore` incluye `.env` y `.env.*`.
- El modo nube (futuro) leerá la llave de la variable de entorno, nunca de un archivo del repo.
- La llave **no** se registra en logs ni se envía a la interfaz.

> **Hallazgo (entorno del usuario, no del repo):** `OPENAI_API_KEY` está definida en texto
> plano al final de `~/.zshrc`. Recomendación: moverla a un archivo con permisos `600`
> (p. ej. `~/.config/ingles-teacher/env`) o guardarla en el Llavero de Accesos de macOS, y cargarla
> desde ahí. Mientras este en el shell, cualquier proceso que herede el entorno puede leerla.

### 2.5 Audio y privacidad

- El audio **solo vive en memoria** mientras se graba: no se escribe a disco ni se envía a ningún servicio.
- La captura empieza **solo** con una acción explícita del usuario (botón) y se libera al detenerse
  o al cerrar la app.
- La interfaz muestra de forma visible cuando se está escuchando y el nivel de entrada.
- En macOS el bundle incluye `NSMicrophoneUsageDescription` (`src-tauri/Info.plist`), obligatorio
  para que el sistema muestre el permiso y no mate la app.
- Los logs registran el **nombre del dispositivo** y la frecuencia, nunca el contenido del audio.
- El audio de referencia ("escuchar cómo se dice") sale de la **síntesis local del
  sistema** (en macOS, `/usr/bin/say`): sin red y sin disco; el texto que se habla es
  la palabra que la persona escribió en la interfaz.
- Reproducir la propia toma ("escuchar cómo lo dijiste") construye el WAV en memoria
  y lo envía por IPC; la interfaz lo reproduce desde un Blob y lo libera al desmontar.
  Tampoco se escribe a disco.

### 2.6 Red

Por defecto la app **no hace peticiones de red**. Las descargas de modelos (cuando lleguen) irán
con SHA-256 verificado, como ya hace `matematicas-teacher`. El modo nube será opt-in y la interfaz
dirá claramente cuándo se manda audio a un servicio externo.

### 2.7 Sistema de archivos

Solo se crea y usa `<app_data_dir>/models`. No hay acceso a archivos del usuario ni diálogo
de archivo concedido a la ventana.

---

## 3. Pendientes de seguridad

| Pendiente | Prioridad | Nota |
|---|---|---|
| Instalar `gitleaks` | media | El hook de git ya lo intenta usar pero no está instalado: `brew install gitleaks` |
| CI con `npm run security:audit` | media | Evita entrar con dependencias vulnerables |
| Firmar y notarizar el .app de macOS | media | Sin firma, macOS es más estricto con el micrófono |
| Auditar sherpa-onnx / llama.cpp al integrarlos | alta | Son nativos y pesados; revisar antes de usarlos |
| Verificar SHA-256 de todo modelo descargado | alta | Ya es el patrón en `matematicas-teacher` |
| Revisar permisos de cada capability nueva | media | Añadir solo lo necesario |

---

## 4. Cómo revisar de nuevo

```bash
npm run security:audit     # npm audit + OSV sobre Cargo.lock
npm audit                  # solo JavaScript
cargo audit                # si se prefiere la herramienta oficial de RustSec
```

Cualquier hallazgo se anota aquí con fecha y decisión (arreglar / aceptar riesgo).