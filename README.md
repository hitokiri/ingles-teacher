<p align="center">
  <img src="src-tauri/icons/icon.png" alt="Icono de ingles-teacher" width="96" />
</p>

# ingles-teacher

Compañero para **aprender y practicar inglés** que corre en tu computadora: pronunciación,
conversación, vocabulario, diccionario y juegos. Todo funciona **sin internet**: el audio
nunca sale de tu máquina y los modelos se descargan una sola vez, con verificación SHA-256.

> Proyecto en desarrollo. El plan completo está en [`docs/PLAN.md`](docs/PLAN.md).

## Estado actual

Fase 0 completa, Fase 1 entregada, prosodia (F2) en marcha y la conversación
con el compañero (M4): motor local con catálogo de modelos e interfaz para
hablar o escribir.
Validado en hardware real (Apple M4 Pro, macOS, micrófono integrado):

- [x] Estructura Tauri v2 + React 19 + TypeScript + Vite
- [x] Pruebas unitarias (Vitest, 74), e2e (Playwright, 28) y Rust (cargo test,
      97 de la app + 7 del worker) con mock del backend
- [x] Captura de micrófono con `cpal` + medidor de nivel en la interfaz
- [x] Fin de turno por VAD de energía (silencio ≥ 700 ms, voz mín 200 ms, máx 20 s) → evento `turn-complete`
- [x] STT local con whisper.cpp (`whisper-rs`, Metal en Apple Silicon); modelos tiny/base/small
      descargables desde la propia app con progreso y SHA-256 verificado
- [x] Scoring de pronunciación (F1): diccionario CMU incrustado, distancia de edición
      ponderada con backtrace, matriz de confusiones es→en, veredictos y consejos
      de articulación en español (IPA, no ARPAbet)
- [x] Prosodia (F2, DSP puro): F0 por autocorrelación, contorno (subiendo/bajando/plano),
      % de voz y ritmo en ppm, con sparkline en la interfaz
- [x] Audio de referencia: *Escuchar cómo se dice* (síntesis local del sistema, sin red)
      y *Escuchar cómo lo dijiste* (la propia toma como WAV en memoria) en cualquier
      veredicto que no sea «Correcto»
- [x] Rediseño visual «cuaderno cálido» ([`DESIGN.md`](DESIGN.md))
- [x] Conversación con el compañero (M4): motor de inferencia local (worker
      aparte, llama.cpp con Metal) y catálogo de modelos Qwen3.5 descargables
      con sus bondades y debilidades
- [x] Conversación con el compañero en la interfaz: elegir el tema de la
      charla (sugeridos, al azar 🎲 o propios que se guardan), hablar
      (micrófono + fin de turno por VAD) o escribir, transcribir y recibir
      respuesta del modelo local, con lectura TTS de sus respuestas
- [ ] Streaming de transcripción en vivo, correcciones en tarjeta propia,
      vocabulario + SRS, diccionario offline, juegos
- [ ] Alineación forzada ONNX + GOP (el pendiente grande de F2; decisión y medidas en
      [`docs/FASE2.md`](docs/FASE2.md))

## Requisitos

- Node.js 20+
- Rust (estable) y [Xcode Command Line Tools](https://developer.apple.com/xcode/resources/) en macOS
- En macOS el PATH de Rust debe incluir `~/.cargo/bin` (o el binario del toolchain)

## Cómo correrlo

```bash
npm install          # dependencias
npm run tauri:dev    # app de escritorio con backend real
npm run dev          # solo frontend (en el navegador el backend no responde)
```

La primera vez, descarga un modelo de reconocimiento desde la propia app (la sección
**Modelos**); sin modelo no se puede transcribir. La sección **Modelo de conversación**
ofrece el catálogo del compañero (de ~0.9 a ~2.6 GB) con las bondades y debilidades de
cada cuantización, para elegir según tu máquina. El audio solo vive en memoria:
nunca se escribe a disco ni se envía a ningún servicio ([`docs/SEGURIDAD.md`](docs/SEGURIDAD.md)).

## Pruebas

```bash
npm run test:run         # pruebas unitarias (Vitest)
npm run typecheck        # TypeScript sin emitir
npm run test:e2e         # pruebas e2e con el backend simulado
npm run security:audit   # vulnerabilidades en dependencias JS y Rust
cargo test --manifest-path src-tauri/Cargo.toml   # pruebas del backend Rust
```

## Estructura

```
src/            frontend React
  components/   componentes reutilizables (PronunciationPractice, ModelManager…)
  lib/          contratos con el backend (tauri.ts, audio.ts, modules.ts)
  pages/        pantallas
e2e/            pruebas e2e + mock de Tauri
src-tauri/      backend Rust (Tauri v2)
  src/audio/    captura cpal + VAD + encoder WAV
  src/stt/      motor de reconocimiento (whisper-rs)
  src/pronounce/ scoring F1 (CMU dict, distancia fonética, confusiones)
  src/prosody/  F0 y ritmo por DSP puro
  src/tts/      audio de referencia (síntesis local del sistema)
  src/models/   descarga de modelos con progreso y SHA-256
docs/           PLAN.md, FASE2.md, SEGURIDAD.md
DESIGN.md       sistema visual «cuaderno cálido»
```

## Decisiones técnicas

Resumen (el detalle y el porqué están en `docs/PLAN.md` y `docs/FASE2.md`):

| Tema | Decisión |
|---|---|
| UI | Tauri v2 + React 19 + TS, diseño «cuaderno cálido» |
| Audio | Captura en Rust (`cpal`), 16 kHz mono, solo memoria |
| STT | Local: whisper.cpp (`whisper-rs`) con Metal; streaming sherpa-onnx para conversación queda previsto |
| TTS | Por ahora la síntesis local del sistema (macOS); TTS empaquetado (sherpa-onnx) para otras plataformas |
| Pronunciación | F1: CMU dict + distancia fonética + confusiones es→en. F2: prosodia por DSP (entregada) + alineación forzada ONNX con onnxruntime-rs (decidido, pendiente) |
| LLM | Local con llama.cpp (pendiente) |
| Nube | Opcional, con `OPENAI_API_KEY` desde variable de entorno |

## Licencia

Pendiente de definir.