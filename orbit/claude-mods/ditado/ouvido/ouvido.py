"""Protótipo do motor de voz: ouve o microfone e escreve cada frase assim que você faz uma pausa.

Nada vai para o disco nem para a rede: o áudio fica na memória e é descartado depois de transcrito.
"""

import argparse
import fcntl
import json
import os
import pathlib
import signal
import subprocess
import sys
import time

import numpy as np
from faster_whisper import WhisperModel

RATE = 16000
BLOCK = RATE // 10  # 100 ms


def config():
    own = json.loads((pathlib.Path(__file__).parent / "ouvido.json").read_text())
    mine = pathlib.Path.home() / ".config/regolith/configuracoes/ouvido.json"
    return {**own, **json.loads(mine.read_text())} if mine.is_file() else own


def load(cfg):
    start = time.monotonic()
    # só placa de vídeo: onde ela não existe, o caminho é o /voice de sempre
    model = WhisperModel(cfg["modelo"], device="cuda", compute_type="int8_float16")
    print(f"modelo {cfg['modelo']} na placa de vídeo, carregado em {time.monotonic() - start:.1f}s", file=sys.stderr)
    return model


def transcribe(model, cfg, audio):
    start = time.monotonic()
    segments, _ = model.transcribe(
        audio,
        language=cfg["idioma"],
        # um exemplo pontuado, no jeito de falar de quem usa, ensina o vocabulário sem perder vírgulas e pontos
        initial_prompt=cfg["exemplo"],
        vad_filter=True,
        condition_on_previous_text=False,
    )
    text = " ".join(s.text.strip() for s in segments)
    seconds = len(audio) / RATE
    print(f"[{seconds:.1f}s de fala, {time.monotonic() - start:.2f}s para escrever]", file=sys.stderr)
    return text


def decode(path):
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", path, "-f", "s16le", "-ar", str(RATE), "-ac", "1", "-"],
        stdout=subprocess.PIPE,
        check=True,
    ).stdout
    return np.frombuffer(raw, np.int16).astype(np.float32) / 32768


def claude_is_speaking():
    """O mod `voz` segura esta trava enquanto toca: sem isso o microfone ouviria o próprio Claude."""
    path = os.path.join(os.environ.get("XDG_RUNTIME_DIR", "/tmp"), "claude-voz.lock")
    try:
        lock = os.open(path, os.O_RDONLY)
    except OSError:
        return False
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        fcntl.flock(lock, fcntl.LOCK_UN)
        return False
    except BlockingIOError:
        return True
    finally:
        os.close(lock)


def listen(model, cfg):
    mic = subprocess.Popen(
        ["parec", "--format=s16le", f"--rate={RATE}", "--channels=1", "--latency-msec=100"],
        stdout=subprocess.PIPE,
    )
    print(f"pode falar. Ctrl+C sai; {cfg['silencioDesliga']}s em silêncio também.", file=sys.stderr)
    phrase, before, quiet, speaking = [], [], 0.0, False
    try:
        while True:
            raw = mic.stdout.read(BLOCK * 2)
            if len(raw) < BLOCK * 2:
                sys.exit("o microfone parou de responder")
            block = np.frombuffer(raw, np.int16).astype(np.float32) / 32768
            if claude_is_speaking():
                phrase, before, speaking = [], [], False
                continue
            loud = float(np.sqrt(np.mean(block**2))) > cfg["limiar"]
            quiet = 0.0 if loud else quiet + BLOCK / RATE
            if loud and not speaking:
                speaking, phrase = True, list(before)
                print("[ouvindo]", file=sys.stderr, flush=True)
            before = [*before, block][-3:]  # o começo da palavra, antes de passar do limiar
            if speaking:
                phrase.append(block)
                if quiet >= cfg["silencioFimDaFrase"]:
                    speaking = False
                    text = transcribe(model, cfg, np.concatenate(phrase))
                    if text:
                        print(text, flush=True)
            elif quiet >= cfg["silencioDesliga"]:
                return
    except KeyboardInterrupt:
        pass
    finally:
        mic.terminate()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arquivo", help="transcreve um arquivo de áudio em vez do microfone")
    parser.add_argument("--marca", help="só para achar e encerrar este processo")
    parser.add_argument("--silencio", type=float, help="segundos calado até desligar")
    args = parser.parse_args()

    def stop(*_):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, stop)  # encerra o parec junto
    cfg = config()
    if args.silencio:
        cfg["silencioDesliga"] = args.silencio
    model = load(cfg)
    if args.arquivo:
        print(transcribe(model, cfg, decode(args.arquivo)))
    else:
        listen(model, cfg)


if __name__ == "__main__":
    main()
