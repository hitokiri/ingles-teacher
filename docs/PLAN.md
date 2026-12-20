# Plan del proyecto — "ingles-teacher" (repo `ingles-teacher`)

> Nombre de producto: **ingles-teacher** (título de trabajo; el repo es `hitokiri/ingles-teacher`).
> Estado: en desarrollo. Fecha: 2026-12-20.
>
> **Progreso:** Fase 0 completa (captura `cpal`, VAD de energía, STT whisper-rs con
> descarga de modelos), Fase 1 entregada (scoring de pronunciación con CMU + confusiones
> es→en), primer incremento de F2 entregado (prosodia por DSP). El bucle de conversación
> (M4) tiene su primer incremento entregado (2026-12-20): vista `Conversation`, micrófono
> con VAD → STT → compañero local (Qwen3.5 GGUF descargable desde la app), temas de
> charla y lectura TTS. La alineación forzada ONNX quedó decidida con medidas en mano en
> [`docs/FASE2.md`](FASE2.md) y es el siguiente paso. La seguridad está documentada en
> [`docs/SEGURIDAD.md`](SEGURIDAD.md) y el sistema visual en [`DESIGN.md`](../DESIGN.md).
>
> **Dónde nos quedamos y qué sigue: §14.**

---

## 0. Concepto

Un profesor de inglés que **no se comporta como profesor**, sino como un **colega / compañero de práctica**:
alguien con quien conversas, te equivocas sin vergüenza, y te corrige como te lo diría un amigo que habla bien inglés.

Principios de diseño:

1. **Compañero, no evaluador.** La corrección es secundaria frente a mantener la conversación viva.
2. **Hablar desde el minuto uno.** El objetivo no es "aprender inglés", es "usar inglés".
3. **Error tolerante.** Un "casi correcto" cuenta como intento válido, no como fracaso.
4. **Todo offline por defecto.** Funciona sin internet; la nube (OpenAI) es opcional y opt-in.
5. **Progreso visible.** Vocabulario, rachas, fonemas difíciles y conversaciones completadas.

---

## 1. Decisiones ya tomadas

| Tema | Decisión |
|---|---|
| Repo / carpeta | `ingles-teacher` (repo git ya creado, vacío, remote `hitokiri/ingles-teacher`) |
| Stack | **Tauri v2 + React 19 + TypeScript + Vite** (mismo patrón que `matematicas-teacher`) |
| Testing | Vitest (unidad) + Playwright (e2e), reutilizando el `tauri-mock` existente |
| LLM | **Local** con `llama-cpp-2` (como ya está en `matematicas-teacher`) |
| Voz (TTS) | **sherpa-onnx** (Piper/Kokoro) para empaquetar; en macOS ya funciona con la síntesis local del sistema (`tts/`, 2026-12-20) |
| Voz (STT) | **whisper.cpp** vía `whisper-rs` entregado (Metal); sherpa-onnx streaming queda para el modo conversación |
| Pronunciación | **Por fases**: F1 = transcripción + coincidencia fonética; F2 = alineación forzada |
| Plataforma | macOS primero (Apple Silicon, Metal), empaquetado multiplataforma después |
| API key | `OPENAI_API_KEY` **solo** desde variable de entorno, nunca en el repo (modo nube opcional) |

---

## 2. Mapa de módulos (features)

| # | Módulo | Descripción | Prioridad |
|---|---|---|---|
| M1 | **Captura de audio** | Micrófono → PCM 16 kHz mono, VAD, detección de fin de turno | 🔴 P0 |
| M2 | **STT** | Habla → texto (streaming + batch) | 🔴 P0 |
| M3 | **Scoring de pronunciación F1** | ¿Se dijo correcta la palabra? Score + fonemas dudosos | 🔴 P0 |
| M4 | **Conversación** | Bucle hablar/escuchar con el compañero, corrección amable | 🔴 P0 |
| M5 | **Vocabulario + SRS** | Palabras nuevas, repaso espaciado (FSRS), contexto de uso | 🟠 P1 |
| M6 | **Diccionario offline** | Búsqueda, definición, IPA, audio, ejemplos | 🟠 P1 |
| M7 | **Juegos** | Matching palabra↔imagen, oración↔acción, anagramas, armar diálogos | 🟡 P2 |
| M8 | **Scoring F2 (alineación forzada)** | Fonemas exactos, GOP, entonación. Entonación/ritmo vía DSP entregado (2026-12-19, `prosody/`); alineación+GOP por letra entregados (2026-12-20, `align/`); pendiente integrar en el score y calibrar umbrales (ver `docs/FASE2.md`) | 🟡 P2 |
| M9 | **Progreso / perfiles** | Historial de errores por fonema, nivel CEFR, estadísticas | 🟡 P2 |
| M10 | **Modo nube opcional** | Usar `OPENAI_API_KEY` para STT/LLM si el usuario lo activa | ⚪ P3 |

---

## 3. Arquitectura

```
┌────────────────────────── Frontend (React + TS) ──────────────────────────┐
│  Pantallas: Home · Conversación · Pronunciación · Vocabulario · Juegos    │
│  Estado: Zustand/Context · i18n es/en · tema · accesibilidad              │
└───────────────▲──────────────────────────────────────┬────────────────────┘
                │ eventos Tauri (audio_parcional,       │ commands (invoke)
                │ turno_detectado, score_listo)         │
┌───────────────┴──────────────────────────────────────▼────────────────────┐
│                            Backend (Rust / Tauri)                          │
│                                                                            │
│  audio/         cpal: captura 16k mono f32, ring buffer, eco (AEC)        │
│  vad/           sherpa-onnx Silero VAD → inicio/fin de turno              │
│  stt/           streaming zipformer (en vivo) + batch whisper (grading)   │
│  phonetics/     CMU dict + espeak-ng → fonemas, distancia, score         │
│  align/         (F2) alineación forzada, GOP                             │
│  tts/           sherpa-onnx Piper/Kokoro (voz del compañero)             │
│  llm/           llama.cpp: compañero, corrector, generador de ejercicios │
│  dictionary/    SQLite FTS5: entradas, IPA, definiciones, ejemplos       │
│  srs/           FSRS: repaso espaciado de vocabulario                    │
│  progress/      SQLite: sesiones, errores por fonema, nivel              │
│  cloud/         (opt-in) cliente OpenAI usando OPENAI_API_KEY del entorno│
└────────────────────────────────────────────────────────────────────────────┘
```

**Regla importante:** todo el audio se procesa en Rust. El frontend solo recibe eventos
(texto parcial, turnos terminados, scores). Esto evita las limitaciones de permisos y
latencia de `getUserMedia` en WKWebView y nos da control del buffer.

### Estructura de carpetas propuesta

```
ingles-teacher/
├── src/                     # frontend React
│   ├── components/          # ChatPanel, PronunciationCard, WordGame, DictSearch…
│   ├── lib/                 # tauri.ts (wrapper de commands), audio.ts, srs.ts
│   └── styles/
├── src-tauri/
│   ├── src/
│   │   ├── main.rs
│   │   ├── audio/           # capture.rs, vad.rs, echo.rs
│   │   ├── stt/             # engine.rs, streaming.rs, batch.rs, models.rs
│   │   ├── phonetics/       # lexicon.rs, distance.rs, score.rs, confusion.rs
│   │   ├── align/           # (F2)
│   │   ├── tts/             # (port de matematicas-teacher/src/voice)
│   │   ├── llm/             # engine.rs, prompts.rs, tools.rs
│   │   ├── dictionary/      # store.rs, search.rs, import.rs
│   │   ├── srs/             # fsrs.rs
│   │   ├── progress/        # db.rs, sessions.rs
│   │   └── commands.rs      # API expuesta al frontend (tauri-specta)
│   └── models/              # descargas en runtime (como en matematicas-teacher)
├── data/                    # diccionarios, corpus de test, assets de juegos
├── docs/
│   ├── PLAN.md              # este archivo
│   ├── AUDIO.md             # decisiones técnicas de voz
│   └── PRONUNCIATION.md     # diseño del scoring
└── tests/                   # corpus de pronunciación (ver §6.7)
```

---

## 4. Fase 0 — Spike de audio (lo primero, como pediste)

**Objetivo:** demostrar de punta a punta "hablo → sé qué dije → sé si fue correcto".

### 4.1 Captura de micrófono

- Crate `cpal` en Rust: entrada a **16 kHz, mono, f32**, chunks de ~32 ms (512 muestras) para streaming.
- Permisos macOS:
  - `NSMicrophoneUsageDescription` en `Info.plist` (obligatorio, si no el sistema mata la app).
  - Capability de Tauri para audio si se expone algo al frontend.
- **Echo cancellation**: el compañero habla por TTS mientras potencialmente se escucha.
  - MVP: **half-duplex** (no se escucha mientras habla la app) → simple y suficiente.
  - Después: AudioUnit `kAudioUnitSubType_VoiceProcessingIO` para AEC real (barge-in).
- Fallback de desarrollo: `getUserMedia` en el frontend para prototipar rápido sin compilar Rust.

### 4.2 VAD y fin de turno

- `sherpa-onnx` trae **Silero VAD** integrado: sirve para cortar la grabación cuando hay silencio.
- Política de turno (configurable): silencio ≥ 700 ms → fin de turno; máx 20 s; mínimo 200 ms de voz.

### 4.3 Elección del motor STT (comparativa)

| Criterio | **sherpa-onnx streaming (Zipformer EN)** | **whisper.cpp vía `whisper-rs`** |
|---|---|---|
| Tiempo real | ✅ streaming nativo, resultados parciales | ⚠️ batch (o streaming con `whisper-cpp-plus`) |
| Precisión EN | Buena | **Mejor**, especialmente con acentos |
| Timestamps por palabra | ✅ | ✅ (y `--dtw` para timestamps más finos) |
| Latencia | Baja (~100–300 ms) | Mayor (segmento completo) |
| Integración | ✅ **ya tenemos sherpa-onnx en el proyecto** | Nueva dependencia + build de C++ |
| Metal/GPU | CPU (suficiente, modelos pequeños) | ✅ Metal en Apple Silicon |
| Tamaño modelo | ~50–300 MB | tiny ~75 MB → small ~466 MB |

**Decisión propuesta (a validar en el spike):**

- **Conversación en vivo** → sherpa-onnx streaming Zipformer EN (baja latencia, ya lo tenemos).
- **Calificación de pronunciación** → whisper.cpp `small`/`medium` quantizado en batch
  (más preciso al transcribir, y los timestamps sirven para alinear palabra ↔ palabra).
- Si el spike muestra que sherpa-onnx offline basta para ambos, **unificamos en sherpa-onnx**
  y nos ahorramos una dependencia.

### 4.4 Criterios de aceptación del spike

- [ ] Grabar 10 frases en inglés y transcribirlas con **WER < 15%** en condiciones normales de sala.
- [ ] Latencia de primera palabra parcial **< 500 ms** en modo conversación.
- [ ] Detección de fin de turno confiable en 9/10 intentos.
- [ ] Funciona **sin internet** (modo avión).
- [ ] Consumo de RAM estable (< 1.5 GB con el modelo mediano cargado).

### 4.5 Riesgo conocido: el sesgo de Whisper

Whisper **tiende a "corregir"** lo que oye: si dices *sink* con acento, puede transcribir *think*.
Esto rompe el scoring de pronunciación. Mitigaciones (a probar en el spike):

1. Usar los **logprobs / confidence** de los tokens: baja confianza → sospecha.
2. **Decodificación restringida** a la palabra objetivo (vocabulario forzado) cuando evaluamos una palabra concreta.
3. Comparar **transcripción libre vs transcripción forzada** a la palabra esperada: si difieren, hubo desviación.
4. En F2, la **alineación forzada** elimina el problema (no pregunta "¿qué dijo?" sino "¿dónde está este fonema?").

---

## 5. Scoring de pronunciación — Fase 1 (diseño concreto)

### 5.1 Pipeline

```
audio del usuario (16k mono)
   │
   ├─► STT batch con timestamps por palabra
   │        └─► texto reconocido + tiempos
   │
   ├─► palabra objetivo (del ejercicio) + texto reconocido
   │        └─► alineación por posición (DTW ligero sobre palabras)
   │
   ├─► fonemización:
   │        • palabra objetivo → fonemas con CMU Pronouncing Dictionary (ARPAbet)
   │        • palabra reconocida → fonemas con CMU o espeak-ng (para OOV)
   │
   ├─► comparación fonética:
   │        • distancia de edición sobre fonemas (con costos ponderados)
   │        • similitud de rasgos (/voiced/ vs /voiceless/, vocales largas/cortas…)
   │        • matriz de confusiones típicas es→en
   │
   └─► score 0–100 + clasificación + fonemas dudosos
```

### 5.2 Datos fonéticos

- **CMU Pronouncing Dictionary** (dominio público, ~134k palabras, ARPAbet) → base principal.
- **espeak-ng** ya viene empaquetado con Piper en `matematicas-teacher` → sirve para fonemizar
  palabras fuera del diccionario y para generar pronunciaciones de referencia.
- Normalizar ARPAbet → IPA para mostrar al usuario (la interfaz debe mostrar IPA, no ARPAbet).

### 5.3 Matriz de confusiones típicas hispanohablante → inglés

Estos pares pesan más que otros al calcular el score (un error aquí es "esperado" y se
comenta didácticamente; un error fuera de esta lista es más grave):

| Fonema inglés | Error típico | Ejemplo |
|---|---|---|
| /θ/ (think) | → /s/ o /t/ | *sink* por *think* |
| /ð/ (this) | → /z/ o /d/ | *dis* por *this* |
| /ʃ/ (she) | → /tʃ/ | *ch* por *sh* |
| /v/ (very) | → /b/ | *bery* por *very* |
| /w/ (we) | → /g/ o /b/ | *gu* por *we* |
| /h/ (house) | omitido | *ouse* |
| /ɪ/ vs /iː/ | no se distingue largo/corto | *ship* / *sheep* |
| /æ/ | → /e/ o /ʌ/ | *cat* / *cut* |
| /ŋ/ (sing) | → /n/ | *sin* por *sing* |
| /r/ postvocálica | omitida o vibrada | *car*, *water* |
| Grupos consonánticos finales | se inserta vocal | *asks* → *askes* |
| Schwa /ə/ | se pronuncia plena | *about* → *a-bout* |

### 5.4 Score y clasificación

```json
{
  "target": "think",
  "heard": "sink",
  "score": 62,
  "verdict": "close",          // correct | close | review | wrong
  "phonemes": [
    { "expected": "TH", "heard": "S", "ok": false, "tip": "lengua entre los dientes" }
  ],
  "confidence": 0.71,
  "word_confidence": 0.44
}
```

Umbrales iniciales (ajustables con datos reales):

| Score | Verdict | Acción en la UI |
|---|---|---|
| ≥ 85 | `correct` | ✅ sigue, no interrumpe |
| 65–84 | `close` | 💬 "casi… ¿probamos otra vez?" |
| 40–64 | `review` | 🔁 repite + consejo fonético concreto |
| < 40 | `wrong` | 🧩 descompone en sílabas, modela la pronunciación |

### 5.5 Feedback

- Plantillas deterministas por par de confusiones (rápido, sin LLM, offline).
- El **LLM** redacta la explicación amable y la reformulación de la frase ("como te lo diría un amigo").
- Nunca corregir más de 2 cosas por intervención (sino frustra).

### 5.6 Honestidad sobre las limitaciones

Fase 1 **no** mide entonación, ritmo ni acento; solo "¿la palabra es reconocible y se parece a la correcta?".
Es suficiente para el 80% de los ejercicios. La entonación y la precisión fonológica fina llegan en F2/F3.

### 5.7 Cómo probarlo sin grabar audio humano (clave para CI)

Truco para tener tests automatizados desde el día 1:

1. **Positivos:** sintetizar con Piper EN (voz nativa) las palabras del corpus → el scorer debe dar ≥ 85.
2. **Negativos sintéticos:** modificar la síntesis (cambiar /θ/→/s/, acortar vocales, eliminar /h/)
   → el scorer debe marcar `review`/`wrong` y señalar el fonema correcto.
3. **Corpus real:** 30–50 palabras grabadas por el usuario (y, si se puede, 2–3 hablantes no nativos)
   como golden set para calibrar umbrales.

Esto da regresiones automáticas del scoring sin depender de datos externos.

---

## 6. Scoring — Fase 2 (alineación forzada)

- Modelo: **torchaudio MMS-FA** (wav2vec2 + CTC, soporta muchísimos idiomas) o *ctc-forced-aligner*.
  Dán **tiempos por fonema** y scores de confianza por fonema → base para un **GOP** casero
  (Goodness of Pronunciation) sin depender de Kaldi.
- Empaquetado: dos opciones
  - **(a) sidecar Python** empaquetado con la app (simple, pesado ~200 MB), o
  - **(b) export a ONNX** y ejecutarlo con sherpa-onnx/onnxruntime en Rust (más limpio, más trabajo).
  - Decidir en F2 con medidas en mano.
- Alternativa comercial (si el usuario quiere precisión máxima): **Azure Speech Pronunciation
  Assessment** (score por fonema, fluidez, entonación, completitud). Requiere llave de Azure
  (distinta de `OPENAI_API_KEY`) → siempre opcional y explícita.

---

## 7. Módulo de conversación (M4)

### Bucle

```
compañero habla (TTS) ──► usuario escucha
usuario habla ──► VAD ──► STT streaming (texto parcial en vivo)
                     └──► fin de turno ──► LLM (contexto + nivel + errores recientes)
                                              ├──► respuesta (texto) ──► TTS
                                              ├──► corrección (si toca) ──► tarjeta amable
                                              └──► vocabulario nuevo ──► SRS
```

### Reglas del compañero

- **Corrección diferida por defecto:** primero responde al contenido, luego ofrece el arreglo
  ("by the way…"). El usuario puede desactivar la corrección en caliente.
- **Nivel adaptativo (CEFR A1→C1):** longitud de frase, vocabulario y velocidad de TTS se ajustan.
- **Temas y roles:** pedir café, entrevista de trabajo, viajar, small talk, debatir.
- **Modo "colega":** informalidad permitida, muletillas, humor; el LLM tiene un system prompt fuerte al respecto.
- **Métricas por sesión:** palabras/min, pausas, muletillas ("um", "like"), % de frases correctas,
  palabras nuevas retenidas.

---

## 8. Vocabulario, diccionario y SRS

- **Diccionario offline:**
  - Definiciones: **WordNet** (inglés) + extracto de **Wiktionary** (kaikki.org) para ejemplos y etimología.
  - Traducciones es↔en: bundles de **Freedict** (verificar licencia de cada bundle) o, como
    respaldo, **traducción con el LLM local**.
  - Fonética: **IPA** desde Wiktionary/CMU + **audio de referencia** sintetizado con TTS.
  - Todo en **SQLite FTS5** para búsqueda rápida y tolerante a errores.
- **SRS:** algoritmo **FSRS** (mejor que Anki's SM-2, mismo espíritu, implementación simple).
- **Tarjetas de vocabulario:** palabra + IPA + audio + frase de ejemplo + imagen/emoji.
- **Detección automática:** palabras nuevas encontradas en conversación → propose tarjeta.

---

## 9. Juegos (M7)

| Juego | Mecánica | Recursos |
|---|---|---|
| **Matching palabra↔cosa** | arrastrar palabra a imagen/emoji | pack de iconos + emojis por palabra (~1000 comunes) |
| **Oración↔acción** | escuchar/leer frase, elegir la animación correcta | GIFs/animaciones simples o Lottie |
| **Formar palabras** | anagramas con sílabas/letras | lista de palabras por nivel |
| **Armar conversaciones** | ordenar tarjetas para completar un diálogo | plantillas por tema/nivel |
| **Oído activo** | escuchar y elegir la palabra correcta | TTS + audio |

Diseño: cada juego emite eventos al módulo `progress` (aciertos, errores, tiempo) y alimenta el SRS.

---

## 10. Modelo LLM local

- Runtime: `llama-cpp-2` (igual que `matematicas-teacher`, ya resuelve backends y empaquetado).
- Modelo recomendado: **8B instruct cuantizado Q4_K_M** (buen equilibrio calidad/RAM) o
  **4B** para equipos modestos. Contexto ≥ 8k.
- Funciones del LLM (system prompt + *tools* estructuradas):
  - `responder_companero(mensaje, nivel, contexto)`
  - `corregir(frase, errores)` → corrección + explicación breve
  - `generar_ejercicio(nivel, fonema_dificil, vocabulario)` → palabra u oración objetivo
  - `generar_dialogo(tema, nivel)` → tarjetas para el juego
- **Function calling / JSON estricto** para que los juegos reciban datos estructurados.
- Modo nube opcional: mismo contrato, proveedor OpenAI, key desde `OPENAI_API_KEY`.

---

## 11. Roadmap

### Fase 0 — Spike de audio  ✅ **completada** (2026-12-19/20)
- Captura `cpal` + permisos macOS + VAD de energía (silencio ≥ 700 ms, mín 200 ms de voz, máx 20 s) con evento `turn-complete`.
- STT batch con `whisper-rs` (Metal en Apple Silicon); modelos descargables desde la app con SHA-256.
- Decisión: whisper-rs para calificación; el streaming sherpa-onnx queda para el modo conversación.
- **Entregado:** «grabar → transcribir» de punta a punta, validado en hardware real (Apple M4 Pro).
- Pendiente del criterio original: benchmark WER con 10 frases en `docs/AUDIO.md` (el spike validó de punta a punta; el benchmark formal quedó pendiente).

### Fase 1 — Pronunciación F1 + conversación básica  🔶 **parcial**
- [x] STT batch para grading + lexicon CMU incrustado + distancia fonética ponderada con backtrace + score 0–100.
- [x] Matriz de confusiones es→en con consejos de articulación en español (IPA).
- [x] Pantalla "pronunciación": palabra objetivo → grabar → score → veredicto → consejo → repetir (+ escuchas modelo/propia voz desde 2026-12-20).
- [x] Corpus de test del scorer con señales y datos sintéticos (64 pruebas Rust).
- [x] Conversación (M4, primer incremento, 2026-12-20): vista `Conversation` con chat,
      micrófono → VAD → STT → compañero local (worker `ingles-llm-worker` con Qwen3.5
      GGUF descargable desde la app), temas de charla y lectura TTS explícita.
- **Entregable pendiente:** sesión completa de 5 min hablando con la app, con corrección y score.

### Fase 2 — Vocabulario, diccionario y SRS
- SQLite FTS5 + importación de diccionarios + búsqueda.
- FSRS + tarjetas automáticas desde conversación.
- Pantalla de repaso diario.

### Fase 3 — Juegos
- Matching, anagramas, armar diálogos, oído activo.
- Integración con `progress` y SRS.

### Fase 4 — Pronunciación F2 + progreso  🔶 **en marcha**
- [x] Entonación/ritmo por DSP puro (`prosody/`, 2026-12-19): F0, contorno, % de voz, ppm.
- [x] Alineación forzada + GOP vía ONNX (`align/`, 2026-12-20): tiempos y calidad por letra, panel «Tu palabra, letra por letra» (decisión y detalles en `docs/FASE2.md`).
- [ ] **Integrar la alineación en `score_pronunciation`** y calibrar el umbral GOP con el golden set — incluye reconciliar la contradicción de los dos jueces (score 100/100 con letra marcada como floja a la vez; observada con toma real 2026-12-20, pendiente documentado en `docs/FASE2.md`).
- Panel de progreso: fonemas difíciles, vocabulario retenido, historial.

### Fase 5 — Pulido y empaquetado (1–2 semanas)
- Onboarding, selección de voz, descarga de modelos con progreso.
- Empaquetado `.dmg` (reutilizando scripts de `matematicas-teacher`), luego Windows/Linux.
- Accesibilidad (axe + Playwright a11y, ya lo tenemos como patrón).

---

## 12. Riesgos y mitigaciones

| Riesgo | Impacto | Mitigación |
|---|---|---|
| Whisper "corrige" la pronunciación | Alto | §4.5: logprobs, decodificación restringida, F2 |
| Eco entre TTS y micrófono | Alto | Half-duplex al inicio; AEC (VoiceProcessingIO) después |
| Permisos de micrófono en macOS | Medio | `NSMicrophoneUsageDescription` + capability; probar en `.app` firmada, no solo en dev |
| Tamaño de los modelos (STT + LLM + diccionarios) | Medio | Descarga bajo demanda con progreso; modelos quantizados |
| Latencia en conversación | Medio | Streaming + modelo pequeño; presupuesto de latencia medido en CI |
| Licencias de diccionarios/imagen | Medio | Usar solo dominios públicos/CC y verificar bundle por bundle |
| Alcance infinito (muchos módulos) | Alto | Roadmap por fases; cada fase termina en algo utilizable |

---

## 13. Seguridad

- `OPENAI_API_KEY` **solo** se lee de la variable de entorno (ya definida en `~/.zshrc`).
- Nunca se escribe en el código, en `tauri.conf.json`, ni en el repo.
- `.gitignore` desde el primer commit: `node_modules/`, `target/`, `dist/`, `models/`, `.env*`.
- El modo nube es **opt-in** y la UI muestra claramente cuándo se envía audio a un servicio externo.

---

## 14. Próximos pasos inmediatos

(Actualizado 2026-12-20; el historial del scaffold quedó en git.)

### Dónde nos quedamos (sesión de conversación, 2026-12-20)

Entregado y pusheado del bucle de conversación (M4):

- Vista `src/pages/Conversation.tsx`: chat, «🎙️ Hablar» (VAD emite `turn-complete`
  → `transcribe_last` → auto-envío al compañero), «🔊 Escuchar» por respuesta y
  temas de charla (`src/lib/topics.ts`: sugeridos, 🎲 al azar, propios en
  localStorage).
- Compañero local: worker `ingles-llm-worker` en proceso aparte (colisión de ggml
  con whisper.cpp) y catálogo de Qwen3.5 GGUF descargable desde la app con
  progreso/SHA-256/cancelar (commit `3994ce0`).
- Fixes de calidad ya en rama: fuera `[BLANK_AUDIO]` en el origen (`stt/mod.rs`,
  commit `d6af855`); reglas anti-bucle y anti-pasado-inventado en el prompt
  (`llm/mod.rs`); sin veto de `<think>` en el muestreo porque corrompía la
  generación (commit `b9e9712`); el compañero se queda en el tema y no se
  inventa vida propia (commit `dc50057`).

**Siguiente paso inmediato — corte temprano del extravío de razonamiento**
(diseño listo, aún sin implementar). Síntoma medido en uso real: con prompt
completo + historial, el Qwen3.5-2B se distrae pensando en ~50 % de los
intentos y se come los 512 tokens (~6 s de espera por extravío). Hechura en
`src-tauri/llm-worker/src/infer.rs` (`generate_once`):

- Constante `THINK_ABORT_TOKENS: usize = 128`.
- En el loop de generación, tras `generated += 1` y antes del decode: si
  `generated >= THINK_ABORT_TOKENS` y `String::from_utf8_lossy(&out)` empieza
  (tras `trim_start`) con `<think>` y todavía no contiene `</think>`, hacer
  `break`.
- No hace falta señal nueva: el texto parcial sin cierre hace que
  `clean_response` devuelva `None` y `chat` ya reintenta con otra semilla.
  El cambio solo abarata cada extravío de ~6 s a ~1.5 s.
- Por qué 128 es seguro: el bloque vacío `<think>\n\n</think>` cierra en ~6
  tokens; los extravíos medidos nunca cierran (llegan al presupuesto entero).
  Riesgo residual: razonamiento legítimo que cierre entre 128 y 512 tokens
  (no observado).
- Verificación: conversación real multi-turno contando reintentos en stderr
  del worker (mismo patrón del script Python usado en `d6af855`).

Después de eso, por prioridad:

1. Si el 2B sigue divagando tras el corte, el salto al **Qwen3.5-4B-Q4_K_M**
   del catálogo (~2.6 GB; el M4 Pro con 24 GB lo corre cómodo) es la
   escalera natural para sostener el hilo.
2. Integrar la alineación forzada en `score_pronunciation` (ver `docs/FASE2.md`).
3. Corpus golden set (PLAN §5.7) para calibrar umbrales del scoring y del GOP.
4. Benchmark WER pendiente de Fase 0.