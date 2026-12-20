# FASE 2 — Decisión técnica y primer incremento (2026-12-19)

Estado de `docs/PLAN.md` §6 (M8, scoring F2: alineación forzada, GOP,
entonación). El plan pedía **decidir en F2 con medidas en mano** entre dos
empaquetados; este documento registra las medidas tomadas en la máquina de
desarrollo, lo que ya se implementó y la decisión para el resto.

## Medidas (Apple M4 Pro, 24 GB RAM, 334 GB libres, macOS)

| Medida | Valor | Fuente |
|---|---|---|
| Python del sistema | 3.14.7 (homebrew), sin torch | `python3 --version` |
| Wheel de torch para cp314 macOS arm64 | existe en torch 2.16.0 (125 MB) | API de PyPI |
| Repo HF `facebook/mms-fa-300m` | HTTP 401 (gated/renombrado): el modelo MMS-FA se obtiene vía pipeline de torchaudio o descarga manual | API de HF |
| Timestamps que ya da whisper-rs | por segmento (frase), no por fonema | `src-tauri/src/stt/mod.rs` |
| RAM/disco | sobran para cualquiera de las dos opciones | `sysctl` / `df` |

Lectura honesta: la opción (a) *sidecar Python* es técnicamente viable
(hay wheel cp314), pero exige empaquetar un runtime Python de 300 MB+ dentro
del `.app` (fricción de firma/notarización, protocolo de dos procesos) y
queda atada a wheels que nacen y mueren por versión de Python. La opción
(b) *ONNX + onnxruntime-rs* mantiene un solo binario y el export a ONNX es
un paso offline y único en la máquina de desarrollo.

## Decisión

**Opción (b): export a ONNX y ejecución en Rust con onnxruntime-rs**, para
la alineación forzada fonema a fonema y el GOP. Razones:

1. Un solo binario; sin runtime Python empaquetado ni sidecar.
2. El export (wav2vec2 MMS-FA → ONNX) se hace una vez, offline, fuera de la
   app; el runtime pesa unos pocos MB y corre en Metal/CoreML.
3. La segmentación CTC contra el inventario fonético del diccionario CMU
   (que ya está incrustado) son ~150 líneas de Rust; el GOP sale de los
   posteriors por fonema (fonema esperado vs segundo lugar) sin Kaldi.
4. Mientras tanto, los token probabilities que ya expone whisper-rs permiten
   un GOP ligero de respaldo sin esperar el modelo.

Azure Speech Pronunciation Assessment queda como opción comercial
explícita y desactivada por defecto (requiere red y llave aparte;
`docs/SEGURIDAD.md`).

## Incremento entregado en esta sesión (F2 sin modelo nuevo)

La entonación y el ritmo **no** necesitan un modelo de reconocimiento: se
miden con DSP puro sobre el PCM que ya vive en memoria.

- `src-tauri/src/prosody/mod.rs`:
  - F0 por autocorrelación normalizada por cuadro (50 ms / hop 10 ms), con
    **quitar de la media (DC)** antes de correlacionar — sin eso, un offset
    de DC correlaciona "perfecto" en todo lag y disfraza ruido de voz
    (regresión con prueba propia) — e interpolación parabólica del pico.
  - Forma del contorno (subiendo / bajando / plano) por regresión lineal
    mínima cuadráticas; proporción de voz; ritmo en palabras por minuto de
    voz.
  - 8 pruebas unitarias con señales sintéticas (senos, barridos, ruido
    determinista, silencio, DC): nada depende de grabaciones humanas.
- Comando `analyze_prosody` (async, `spawn_blocking`; el audio se clona de
  `AudioState.buffer`, solo memoria).
- UI en "Practicar pronunciación": botón *Analizar prosodia*, sparkline SVG
  del contorno, métricas en claro (tono medio, forma, % de voz, ritmo) y
  notas en español. Pruebas unitaria y e2e incluidas.

## Límites honestos de lo entregado

- El F0 es autocorrelación por cuadro: en mezclas voz/soplido puede haber
  errores de octava; la forma del contorno es una tendencia lineal global.
- El patrón de acento *por sílaba* (cuál sílaba lleva el golpe) exige la
  alineación fonema a fonema: es justo el pendiente que decide esta
  sección, no algo que esta capa pueda inventar.

## Pasos siguientes (orden acordado)

1. Script de export (dev, offline): wav2vec2 MMS-FA(en) → ONNX.
2. Módulo `src-tauri/src/align/`: segmentación CTC + Viterbi sobre el
   inventario CMU; tiempos y posterior por fonema.
3. GOP casero desde los posterior (esperado vs segundo lugar).
4. Integrar en `score_pronunciation`: precisión fonema a fonema + timing,
   y calibrar umbrales con el golden set de PLAN §5.7.

## Actualización 2026-12-20: licencias y mirrors

Antes de escribir el script de export se verificó el estado del ecosistema:

| Hallazgo | Detalle |
|---|---|
| **Los pesos MMS-FA son CC-BY-NC 4.0** | El código de torchaudio es BSD-2, pero los pesos de Meta (`MMS_FA`) son no comerciales. Todos los mirrors ONNX ya hechos en HF (`onnx-community`, `xycld`, `toc3`) son CC-BY-NC 4.0 también |
| Consecuencia | La licencia del proyecto está «pendiente de definir»; si alguna vez se vuelve comercial, la ruta MMS-FA queda descartada y se usa el GOP ligero con los token probabilities de whisper-rs (sin modelo extra) |
| Mirrors no aprovechados | Aunque el export propio es el limpio (una sola vez, offline, pesos de Meta), los mirrors confirman que el grafo ONNX con ejes dinámicos de muestras/frames es viable (1.26 GB fp32, 317 MB uint8) |
| HF `facebook/mms-fa-300m` | Sigue 401 (gated); el export propio evita depender del Hub |

La decisión (opción b, ONNX + onnxruntime-rs) **se mantiene**, ahora con el
matiz de licencia anotado: el export se hace en la máquina de desarrollo, el
`.onnx` resultante queda excluido del repo (binario grande, como los modelos
whisper) y se descarga/obtiene en runtime con el mismo patrón de verificación
SHA-256 que los modelos de reconocimiento.

## Actualización 2026-12-20: export hecho y contrato verificado

El paso 1 de la lista quedó ejecutado en la máquina de desarrollo:

- `scripts/export_align_onnx.py` corrió con el bundle oficial
  (`torchaudio.pipelines.MMS_FA`, pesos de Meta) y produjo
  `model.onnx` (1.2 GB, ejes dinámicos de muestras y cuadros, opset 17) +
  `labels.json` (29 etiquetas, estrella al final), en `~/.cache/ingles-align-onnx`
  (fuera del repo, como los pesos whisper).
- `scripts/check_align_onnx.py` verifica el contrato que consumirá Rust:
  el grafo carga en onnxruntime, acepta cualquier duración (2.55 s → 127
  cuadros, 0.5 s → 24; ~50 cuadros/s), la salida es `(1, cuadros, 29)` en
  log-softmax, y con voz real (`say` de macOS, archivo temporal, nada se
  commitea) el camino greedy recupera 15/15 letras del texto pronunciado.
  Nota: una señal sintética de tono fijo sirve para las formas, pero no para
  probar estructura — los posteriors salen planos con tono puro; la prueba
  de estructura usa voz real.

Siguiente: paso 2, módulo `align/` (segmentación CTC + Viterbi) con
onnxruntime-rs.

## Actualización: la integración ONNX quedó en Rust

### Corrección honesta del inventario

El plan (§6) y las secciones de arriba asumían que MMS-FA alinearía contra
el **inventario fonético CMU**. Al exportar, el inventario real resultó ser
**por carácter** (uroman, 29 etiquetas: letras, apóstrofo, `-` de blanco y
`*` al final — nada de fonemas). Consecuencias:

- La alineación forzada es **letra a letra**, no fonema a fonema: los
  tiempos y el GOP que da el modelo son por carácter.
- El diccionario CMU incrustado sigue donde está: `score_pronunciation`
  compara **fonemas** (IPA, confusiones es→en) y no cambia.
- El pendiente «patrón de acento por sílaba» sigue pendiente: tiempos por
  letra aproximán, pero no sustituyen, la sílaba fonética.

### Qué se implementó

- `src-tauri/src/align/mod.rs`: segmentación CTC (Viterbi sobre la expansión
  `t1 φ t2 …`), `segment_chars` carácter a carácter (sin fusionar
  repetidas) y GOP por tramo (esperado vs mejor alternativa).
- `src-tauri/src/align/engine.rs`: carga del grafo con `ort` 2.0
  (onnxruntime), mapeo texto→índices (minúsculas, solo letras del
  inventario) y **recorte de silencios** antes de correr el grafo: los
  silencios de cola hunden los posteriors del último carácter y la ruta
  Viterbi terminaba antes de llegar (regresión encontrada con prueba de voz
  real).
- Comandos `alignment_status` (¿está instalado el modelo? y dónde) y
  `align_pronunciation` (alineación de la última toma; grafo cacheado tras
  la primera carga, `spawn_blocking`, mínimo 0.5 s de audio).
- UI «Letra a letra»: cada letra con su intervalo, las que el modelo apenas
  sostiene marcadas (GOP < -4) y aviso cuando falta cola. Si el modelo no
  está instalado, la vista lo explica con la ruta exacta en vez de fallar.
- **Instalación manual del modelo, a propósito**: los pesos son CC-BY-NC
  4.0, así que la app nunca los descarga; el usuario copia `mms-fa.onnx` +
  `mms-fa-labels.json` a `<app_data_dir>/models` (pasos en
  `scripts/export_align_onnx.py` / este documento).
- Pruebas: unitarias del cálculo puro y del mapeo/recorte; una `#[ignore]`
  que con voz real (`say` de macOS) verifica que el grafo carga y alinea
  «hello world» **completo** (10/10 letras — el Viterbi debe cubrir todo el
  texto, ver la corrección de terminación más abajo).

### Límites honestos

- GOP por carácter, no por fonema: «th» en "think" se ve como dos letras,
  no como el fonema /θ/ que cuesta a los hispanohablantes.
- El paso 4 del plan (llevar la alineación a `score_pronunciation` y
  calibrar con el golden set) queda como siguiente incremento.

### Corrección: el Viterbi ya no sacrifica las últimas letras

Con las primeras tomas reales apareció el bug: «three» puntuaba 100/100
pero la alineación solo mostraba la «t» y avisaba que «faltaba» el resto.
La expansión CTC no traía blanco final y el backtrace arrancaba en el
argmax de **cualquier** estado final, así que la ruta podía terminar a
mitad de la secuencia cuando la toma cerraba en silencio.

Arreglo (el estándar de la alineación forzada): expansión
`t1 φ t2 φ … tn φ` con blanco final que absorbe el silencio, y backtrace
restringido al mejor de los **dos últimos** estados. Consecuencia
estructural: cada carácter queda alineado siempre (un tramo por letra);
lo que cambia es la *calidad* (GOP) de las letras estiradas sobre
silencio, que la UI marca como flacas. Prueba de regresión con el patrón
exacto del bug (voz + silencio de cola) y la prueba de voz real endurecida
a cobertura completa.

## PENDIENTE (2026-12-20): los dos jueces se contradicen en la UI

Observado con toma real del usuario: «sheep» puntuó **100/100 «¡Correcta!»**
(mientras el panel «Tu palabra, letra por letra» marcaba la **«s»** como
floja —GOP < -4— con el aviso «Una letra sonó lejos de lo esperado»).

Por qué pasa: el score y el panel son **dos jueces independientes**:

| Juez | Qué mide | Veredicto en «sheep» |
|---|---|---|
| `score_pronunciation` (Whisper → diccionario CMU) | si lo *transcrito* corresponde a los fonemas esperados | 100/100 |
| Alineación MMS-FA (GOP por letra) | qué tan bien el *audio* acústicamente sostiene cada letra | «s» floja |

La transcripción puede salir limpia y aun así el modelo acústico no estar
seguro del primer sonido. La UI muestra los dos bloque a la vez sin
reconciliarlos, así que al usuario le parece que la app se contradice.

**Cómo resolverlo** (decidir junto con el paso 4 —integrar la alineación en
`score_pronunciation`— y la calibración del umbral GOP, que hoy sigue
«a ojo»: la prueba `calibrar_gop_con_voz_sintetica` de `align/engine.rs`
imprime la distribución real pero aún no se ha corrido para fijar
`WEAK_GOP`):

1. **Reconciliar las señales**: usar el GOP como insumo del score único
   (paso 4 del plan) para que haya un solo veredicto, o…
2. **Mostrar el panel solo cuando el veredicto no es «correct»** (o como
   detalle plegado), o…
3. **Como mínimo**, explicar la relación entre ambos bloques en la propia
   UI («el veredicto usa la transcripción; el panel es un segundo ojo
   acústico que puede no coincidir»).