"""Exporta el alineador forzado MMS-FA de torchaudio a ONNX (solo desarrollo).

Se ejecuta una vez, fuera de la app, en la máquina de desarrollo:

    python3 -m venv .venv-align && . .venv-align/bin/activate
    pip install torch torchaudio onnx
    python scripts/export_align_onnx.py /destino/salida

Escribe `mms_fa.onnx` (ejes dinámicos de muestras y frames) y `labels.json`
con el inventario de etiquetas del bundle oficial, incluida la columna
estrella `*` (blancos extra que torchaudio usa en la alineación).

Origen de los pesos: bundle oficial torchaudio.pipelines.MMS_FA (Meta).
Licencia de los pesos: CC-BY-NC 4.0 — el .onnx resultante NO va al repo;
se obtiene en runtime igual que los modelos whisper (SHA-256 verificado).

El grafo replica el preprocesado del bundle (normalización de la forma de
onda, log-softmax y columna estrella) para que el runtime en Rust reciba
posteriors listos para la segmentación CTC.
"""

import json
import os
import sys

import torch
import torchaudio

# 34 s de audio: suficiente para que el export fije un tamaño representativo
# con los ejes de muestras y frames dinámicos
SAMPLES = 34 * 16000


class Emissions(torch.nn.Module):
    """Modelo del bundle + preprocesado, con la salida ya en log-probs."""

    def __init__(self, wrapper):
        super().__init__()
        self.wrapper = wrapper

    def forward(self, wav):
        w = self.wrapper
        if w.normalize_waveform:
            wav = (wav - wav.mean()) / torch.sqrt(wav.var(unbiased=False) + 1e-5)
        out = w.model(wav)[0]
        if w.append_star:
            out = torch.cat((out, torch.zeros_like(out[..., :1])), dim=-1)
        return torch.log_softmax(out, dim=-1)


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("uso: python export_align_onnx.py <directorio-salida>")
    out = sys.argv[1]
    os.makedirs(out, exist_ok=True)

    bundle = torchaudio.pipelines.MMS_FA
    model = bundle.get_model(with_star=True).eval()

    torch.onnx.export(
        Emissions(model),
        torch.zeros(1, SAMPLES),
        os.path.join(out, "model.onnx"),
        input_names=["wav"],
        output_names=["emission"],
        dynamic_axes={"wav": {1: "samples"}, "emission": {1: "frames"}},
        opset_version=17,
        dynamo=False,
    )

    with open(os.path.join(out, "labels.json"), "w") as f:
        json.dump(list(bundle.get_labels(star="*")), f)

    print(f"exportado en {out}: model.onnx + labels.json")


if __name__ == "__main__":
    main()