"""Verifica el ONNX exportado del alineador MMS-FA (solo desarrollo).

Uso:
    python scripts/check_align_onnx.py <directorio-con-model.onnx-y-labels.json>

Comprueba lo que la integración en Rust va a depender:

1. El grafo carga en onnxruntime (CPU; en la app correrá con su propio
   execution provider).
2. Acepta una forma de onda de cualquier duración (eje dinámico de
   muestras) y devuelve posteriors con el eje de cuadros dinámico.
3. La salida es (1, cuadros, vocab) con la columna estrella al final y
   normalización log-softmax.
4. Con voz REAL (la genera `say`, solo macOS, en un archivo temporal que
   no se commitea) los posteriors tienen estructura y el camino greedy
   recupera la mayor parte de las letras pronunciadas.

Una señal sintética de tono fijo NO sirve como prueba: el espectro no
cambia y los posteriors salen planos aunque el grafo esté bien.
"""

import json
import os
import subprocess
import sys
import tempfile
import wave

import numpy as np
import onnxruntime as ort

RATE = 16000
# ~50 cuadros por segundo (wav2vec2 con stride 320 a 16 kHz)
FRAMES_PER_SECOND = 50


def hablar(texto: str) -> np.ndarray:
    """Voz real en 16 kHz mono float32, vía `say` + `afconvert` del sistema."""
    directory = tempfile.mkdtemp(prefix="ingles-align-check-")
    aiff = os.path.join(directory, "prueba.aiff")
    wav_path = os.path.join(directory, "prueba.wav")
    subprocess.run(["say", "-o", aiff, texto], check=True)
    subprocess.run(
        ["afconvert", "-f", "WAVE", "-d", f"LEI16@{RATE}", "-c", "1", aiff, wav_path],
        check=True,
    )
    with wave.open(wav_path) as w:
        raw = w.readframes(w.getnframes())
    wav = np.frombuffer(raw, dtype=np.int16).astype(np.float32) / 32768.0
    return wav / np.abs(wav).max() * 0.9


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("uso: python check_align_onnx.py <directorio-salida>")
    directory = sys.argv[1]

    with open(os.path.join(directory, "labels.json")) as f:
        labels = json.load(f)
    print(f"etiquetas: {len(labels)} (última: {labels[-1]!r})")
    assert labels[-1] == "*", "el export debe añadir la columna estrella al final"

    session = ort.InferenceSession(
        os.path.join(directory, "model.onnx"), providers=["CPUExecutionProvider"]
    )
    inp = session.get_inputs()[0]
    out = session.get_outputs()[0]
    print(f"entrada: {inp.name} {inp.shape} | salida: {out.name} {out.shape}")

    texto = "hello world, this is a microphone test"
    wav = hablar(texto)
    print(f"voz de prueba: {len(wav) / RATE:.2f}s")

    # 1) Duraciones distintas: los ejes son dinámicos y la salida es
    #    (batch=1, cuadros, vocab) en log-softmax
    for clip, segundos in ((wav, len(wav) / RATE), (wav[: RATE // 2], 0.5)):
        emission = session.run([out.name], {inp.name: clip.reshape(1, -1)})[0]
        assert emission.ndim == 3 and emission.shape[0] == 1, (
            f"esperaba (1, frames, vocab), llegó {emission.shape}"
        )
        frames, vocab = emission.shape[1:]

        expected_frames = round(segundos * FRAMES_PER_SECOND)
        assert abs(frames - expected_frames) <= 3, (
            f"para {segundos:.2f}s esperaba ~{expected_frames} cuadros, llegaron {frames}"
        )
        assert vocab == len(labels), f"esperaba {len(labels)} columnas, llegaron {vocab}"

        row_sums = np.exp(emission[0]).sum(axis=1)
        assert np.all(np.abs(row_sums - 1.0) < 1e-3), "la salida no es log-softmax"

        # 2) Hay estructura: no todos los cuadros favorecen la misma etiqueta
        distinct = len(set(emission[0].argmax(axis=1).tolist()))
        print(f"{segundos:>5.2f}s -> {frames} cuadros x {vocab} columnas (argmax distintos: {distinct})")
        assert distinct > 1, "posteriors planos: el grafo no discrimina"

    # 3) El camino greedy (colapsando repeticiones y blanks) recupera la voz:
    #    al menos 3 de cada 4 letras del texto aparecen decodificadas
    emission = session.run([out.name], {inp.name: wav.reshape(1, -1)})[0]
    decoded: list[str] = []
    previous: str | None = None
    for index in emission[0].argmax(axis=1).tolist():
        token = labels[index]
        if token != "-" and token != previous:
            decoded.append(token)
        previous = token
    print(f"greedy: {''.join(decoded)}")

    letras = {c for c in texto if c.isalpha()}
    encontradas = letras & set(decoded)
    proporcion = len(encontradas) / len(letras)
    print(f"letras recuperadas: {len(encontradas)}/{len(letras)} ({proporcion:.0%})")
    assert proporcion >= 0.75, f"el greedy perdió demasiadas letras: {sorted(letras - set(decoded))}"

    print("OK: el grafo cumple el contrato que consumirá el backend Rust")


if __name__ == "__main__":
    main()