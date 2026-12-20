#!/usr/bin/env python3
"""Diagnóstico del worker de conversación: calidad de respuesta y extravíos.

Lanza el worker N veces con la misma petición y reporta la respuesta de cada
intento, las tokens/seg y si hubo reintento (cuando el modelo se distrae
pensando `<think>` sin cierre y se gasta el presupuesto — ver MAX_ATTEMPTS en
llm-worker/src/infer.rs). Útil para cambiar de modelo y comprobar que responde
completo y en inglés.

    python3 scripts/repro_worker.py [n]   (n = intentos, default 6)
"""
import json
import os
import subprocess
import sys

HOME = os.path.expanduser("~")
MDIR = os.path.join(HOME, "Library", "Application Support", "com.ingles.teacher", "models")
WORKER = os.path.join(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
    "src-tauri", "target", "debug", "ingles-llm-worker",
)

# Petición mínima que dispara una respuesta real del compañero
SYSTEM = "Eres un compañero de práctica de inglés; responde breve y en inglés."
TURNS = [{"role": "user", "text": "Hello! I like coffee."}]


def run_once() -> None:
    req = json.dumps({"cmd": "chat", "dir": MDIR, "system": SYSTEM, "turns": TURNS})
    p = subprocess.run([WORKER], input=req + "\n", capture_output=True, text=True, timeout=300)
    try:
        reply = json.loads(p.stdout.strip())
        text, tps = reply.get("text", ""), reply.get("tokens_per_second", 0.0)
    except json.JSONDecodeError:
        text, tps = "(sin respuesta)", 0.0
    reintentos = sum(1 for l in p.stderr.splitlines() if "Intento" in l)
    marca = f"REINTENTO×{reintentos}" if reintentos else "directo  "
    print(f"  [{marca}] {tps:5.1f} t/s · {text[:120]}")


def main() -> None:
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 6
    for i in range(n):
        print(f"[{i + 1}/{n}]")
        run_once()
    print("\n(REINTENTO = un extravío de `<think>` sin cierre, atrapado por el reintento)")


if __name__ == "__main__":
    main()
