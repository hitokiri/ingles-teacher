# ingles-teacher

Compañero para **aprender y practicar inglés** que corre en tu computadora: pronunciación,
conversación, vocabulario, diccionario y juegos. Todo funciona **sin internet**.

> Proyecto en desarrollo. El plan completo está en [`docs/PLAN.md`](docs/PLAN.md).

## Estado actual

Scaffold inicial (Fase 0 del plan):

- [x] Estructura Tauri v2 + React 19 + TypeScript + Vite
- [x] Pruebas unitarias (Vitest) y e2e (Playwright) con mock del backend
- [x] Comando `health` en el backend Rust
- [x] Captura de micrófono con `cpal` + prueba de nivel en la interfaz (Fase 0)
- [ ] VAD, motores de voz (STT/TTS) y transcripción en vivo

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

## Pruebas

```bash
npm run test:run         # pruebas unitarias (Vitest)
npm run typecheck        # TypeScript sin emitir
npm run test:e2e         # pruebas e2e con el backend simulado
npm run security:audit   # vulnerabilidades en dependencias JS y Rust
```

La seguridad del proyecto está documentada en [`docs/SEGURIDAD.md`](docs/SEGURIDAD.md).

## Estructura

```
src/            frontend React
  components/   componentes reutilizables
  lib/          contratos con el backend (tauri.ts, audio.ts, modules.ts)
  pages/        pantallas
e2e/            pruebas e2e + mock de Tauri
src-tauri/      backend Rust (Tauri v2)
  src/audio/    pipeline de audio (spike Fase 0)
docs/           PLAN.md y documentos técnicos
```

## Decisiones técnicas

Resumen (el detalle y el porqué están en `docs/PLAN.md`):

| Tema | Decisión |
|---|---|
| UI | Tauri v2 + React 19 + TS |
| Audio | Captura en Rust (`cpal`), 16 kHz mono |
| STT | Local: sherpa-onnx (conversación) + whisper.cpp (calificación) |
| TTS | sherpa-onnx (Piper/Kokoro) |
| LLM | Local con llama.cpp |
| Nube | Opcional, con `OPENAI_API_KEY` desde variable de entorno |

## Licencia

Pendiente de definir.