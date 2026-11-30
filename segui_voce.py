import argparse
import os
import queue
import re
import socket
import sys
import threading
import time
import wave
from pathlib import Path

import numpy as np

SR = 16000
PORTA = 47123
FINESTRA_S = 5.0  # audio ritrascritto a ogni giro: 10-15 parole, abbastanza per ritrovarsi nello script
OGNI_S = 0.7


def paragrafi(testo):
    # Scritto da Shadow, che decide cosa e' un paragrafo: il percorso del copione, poi i paragrafi in ordine.
    percorso, *unita = testo.rstrip("\n").split("\n\n")
    return percorso, unita


def radice(w):
    # Senza desinenze: Whisper sente spesso "agent" per "agents" o "detect" per "detected".
    w = w.removesuffix("'s")
    for fine, minimo in (("ing", 5), ("ed", 4), ("s", 4)):
        if len(w) >= minimo and w.endswith(fine):
            return w[: -len(fine)]
    return w


ESTESE = {"n't": "not", "'ve": "have", "'re": "are", "'ll": "will", "'m": "am", "'d": "would"}


def pezzi(testo):
    # Whisper scrive "I have" dove il copione dice "I've", e "12,000" dove dice "12000".
    for t in re.finditer(r"\d+(?:,\d+)+|[a-z0-9]+(?:'[a-z]+)?", testo.lower().replace("’", "'")):
        w = t.group().replace(",", "")
        corta = next((c for c in ESTESE if w.endswith(c)), None)
        for p in (w[: -len(corta)], ESTESE[corta]) if corta else (w,):
            yield radice(p), t.end()


def parole(testo):
    return [w for w, _ in pezzi(testo)]


SCARTO = 0.2  # parola sentita in piu', saltata o sbagliata: chi legge e Whisper ne fanno di continuo
COMUNE = 0.7  # una parola che si dice comunque prova meno: due bastano per entrare in un paragrafo, una vera no
CAMBIO = 1.4
INDIETRO, VICINO = 20, 15  # parole appena lette in cui si puo' ricadere, e parole avanti in cui si prosegue
DUBBIO, SALTO = 1.0, 4.5  # sotto DUBBIO proseguire non convince, e un salto deve spiegare SALTO in piu'
COMUNI = frozenset(parole(
    "a an and are as at be but by can do for from have he her his i if in is it its me my no not of on or our she so "
    "that the their them then there they this to was we were what when which who will with would you your"))


def vale(w):
    return COMUNE if w in COMUNI else 1.0


def allinea(coda, testo, unita, credito):
    # d: punti del miglior allineamento che finisce li'; e: quelli presi dentro il paragrafo in cui finisce.
    m, n = len(coda), len(testo)
    # Chi parte a meta' di un paragrafo ne ha saltato l'inizio: "of a" alla sesta parola non e' un inizio.
    dentro, salta = [False] * (n + 1), [0.0] * (n + 1)
    for j in range(1, n + 1):
        dentro[j] = j > 1 and unita[j - 2] == unita[j - 1]
        salta[j] = (salta[j - 1] if dentro[j] else 0.0) - SCARTO / 2
    d = [[c] * (n + 1) for c in credito]
    e = [salta[:] for _ in credito]
    for i in range(1, m + 1):
        w, peso, c = coda[i - 1], vale(coda[i - 1]), credito[i]
        sopra, riga, e_sopra, e_riga = d[i - 1], d[i], e[i - 1], e[i]
        for j in range(1, n + 1):
            passo = peso if w == testo[j - 1] else -SCARTO
            v, ev = sopra[j - 1] + passo, (e_sopra[j - 1] if dentro[j] else 0.0) + passo
            if sopra[j] - SCARTO > v:
                v, ev = sopra[j] - SCARTO, e_sopra[j] - SCARTO
            if riga[j - 1] - SCARTO > v:
                v, ev = riga[j - 1] - SCARTO, (e_riga[j - 1] if dentro[j] else 0.0) - SCARTO
            if c > v:
                v, ev = c, salta[j]
            riga[j], e_riga[j] = v, ev
    return d, e


def chiusure(coda, testo, d, minimo):
    # L'ultima parola sentita e' spesso tronca o sbagliata: l'allineamento puo' chiudere su una delle ultime 4.
    m = len(coda)
    for i in range(max(1, m - 3), m + 1):
        for j, w in enumerate(testo, 1):
            if w == coda[i - 1] and d[i][j] > minimo[i]:
                yield d[i][j] - SCARTO * (m - i), i, j


class Segui:
    def __init__(self, unita):
        self.parole, self.unita_di, self.fine, self.testo, self.pieno = [], [], [], "", []
        for k, u in enumerate(unita):
            self.pieno.append(0.0)
            for w, fine in pezzi(u):
                self.parole.append(w)
                self.unita_di.append(k)
                self.fine.append(len(self.testo) + fine)
                self.pieno[k] += vale(w)
            self.testo += u + "\n"
        self.pos = -1

    def contesto(self):
        # Il testo vero e senza Markdown: Whisper imita il prompt, e con le radici scriveva "thi" e "expos".
        if self.pos < 0:
            return ""
        fine = self.fine[self.pos]
        brano = self.testo[max(0, fine - 200) : fine]
        return " ".join(re.findall(r"\w[\w.,;:!?'’%-]*", brano if fine <= 200 else brano.partition(" ")[2]))

    def aggiorna(self, sentito):
        coda = parole(sentito)[-12:]
        if not coda or not self.parole:
            return None
        m, pos, testo, unita = len(coda), self.pos, self.parole, self.unita_di
        da, a = max(0, pos + 1 - INDIETRO), min(len(testo), pos + 1 + VICINO)
        vicine, letti = testo[da:a], pos + 2 - da
        zero = [0.0] * (m + 1)
        d, e = allinea(coda, vicine, unita[da:a], zero)
        # Quanto della coda spiega cio' che si e' gia' letto: muoversi deve spiegare di piu'.
        letto = [max(riga[:letti]) for riga in d]
        resta = max(x - SCARTO * (m - i) for i, x in enumerate(letto))
        # Nel paragrafo in corso basta una parola; per entrare in un altro ne servono due sue.
        vicini = [(tot, -j, da + j - 1) for tot, i, j in chiusure(coda, vicine, d, zero) if j >= letti and (
            unita[da + j - 1] == unita[max(0, pos)] or e[i][j] >= min(CAMBIO, 0.9 * self.pieno[unita[da + j - 1]]))]
        tot, _, j = max(vicini, default=(resta, 0, pos))
        if tot - resta < DUBBIO:
            # Proseguire non spiega quasi niente: forse si e' saltato. Il gia' letto non conta di nuovo altrove.
            credito, lontani = [0.0], []
            for x in letto[1:]:
                credito.append(max(0.0, credito[-1] - SCARTO, x))
            for base, pezzo in ((0, testo[:da]), (a, testo[a:])):
                d, _ = allinea(coda, pezzo, unita[base : base + len(pezzo)], credito)
                lontani += [(t, -abs(base + c - 1 - pos), base + c - 1) for t, _, c in chiusure(coda, pezzo, d, credito)]
            salto = max(lontani, default=(resta, 0, pos))
            if salto[0] - resta >= SALTO:
                tot, _, j = salto
        if tot <= resta:
            return None
        self.pos = j
        return unita[j]


def autotest():
    testo = "C:\\copione.md\n\nHello and welcome everyone.\n\nToday we talk about field reports.\n\nThe new app turns a voice note into a structured report.\n"
    percorso, unita = paragrafi(testo)
    assert percorso == "C:\\copione.md"
    assert unita == ["Hello and welcome everyone.", "Today we talk about field reports.",
                     "The new app turns a voice note into a structured report."]
    assert paragrafi("C:\\vuoto.md\n") == ("C:\\vuoto.md", [])
    s = Segui(unita)
    assert s.aggiorna("hello and welcome everyone") == 0
    assert s.aggiorna("and welcome everyone today we talk") == 1
    assert s.aggiorna("the the the") is None
    assert s.aggiorna("the new app turns a voice") == 2
    assert s.aggiorna("completely unrelated words here") is None and s.pos > 0

    riempi = " ".join(["filler words keep the next paragraph far away"] * 6)
    vero = ["Kestrel detected broken pumps across many sites here in the north, reported by field teams that work almost entirely on their own.",
            riempi, "At the top there's a dispatcher, a person who plans the visits."]
    s = Segui(vero)
    assert s.aggiorna("castrel detect broken pump") == 0
    assert s.aggiorna("detect broken pump across many site here in the north report by feel team that") == 0

    s = Segui(["When I saw the first report, I immediately thought of the old paper forms.",
               "A pump that is broken on the site, they log it as a note, a short message to reach "
               "the office, so people who are not on the site at all."])
    assert s.aggiorna("when i saw the first report i immediately talked of") == 0 and s.parole[s.pos] == "of"
    assert s.aggiorna("a pump that is broken on the on the") == 1
    assert s.parole[s.pos] == "the" and s.pos < 22

    s = Segui(["# Costs", "It's 12,000 euros: we don't know **why**.", "| Year | Cost |\n|---|---|\n| 2024 | 18000 |",
               "So, what now?"])
    assert s.aggiorna("costs") == 0 and s.aggiorna("it is 12000 euros we do not know") == 1
    assert s.contesto() == "Costs It's 12,000 euros: we don't know"
    assert s.aggiorna("know why so") == 1 and s.aggiorna("why so what") == 3
    print("autotest ok")


def carica_modello(nome):
    # cuBLAS per CUDA 12 arriva dal pacchetto pip nvidia-cublas-cu12: le sue DLL vanno rese visibili a ctranslate2.
    try:
        import nvidia.cublas
        dll = Path(nvidia.cublas.__path__[0]) / "bin"
        os.add_dll_directory(str(dll))
        os.environ["PATH"] = str(dll) + os.pathsep + os.environ["PATH"]
    except ImportError:
        pass
    from faster_whisper import WhisperModel, download_model
    # Modello gia' in cache: nessuna richiesta a huggingface.co, che l'antivirus segnala a ogni controllo.
    try:
        nome = download_model(nome, local_files_only=True)
    except Exception:
        nome = download_model(nome)
    try:
        return WhisperModel(nome, device="cuda", compute_type="int8"), "cuda"
    except Exception as e:
        print(f"GPU non disponibile ({e}); uso la CPU, con piu' ritardo")
        return WhisperModel(nome, device="cpu", compute_type="int8"), "cpu"


def microfono(q, nome):
    import pyaudiowpatch as pa

    p = pa.PyAudio()
    if nome is None:
        d = p.get_default_input_device_info()
    else:
        tutti = [p.get_device_info_by_index(i) for i in range(p.get_device_count())]
        ingressi = [d for d in tutti if d["maxInputChannels"] > 0 and not d.get("isLoopbackDevice")]
        # Il nome completo di Windows deve trovare anche la voce MME, che lo tronca a 31 caratteri.
        trovati = [d for d in ingressi if nome.lower() in d["name"].lower()
                   or (d["name"] and nome.lower().startswith(d["name"].lower()))]
        if not trovati:
            sys.exit(f"Nessun microfono con '{nome}' nel nome. Disponibili:\n  " + "\n  ".join(d["name"] for d in ingressi))
        d = trovati[0]
    sr, ch = int(d["defaultSampleRate"]), d["maxInputChannels"]

    def cb(dati, *_):
        x = np.frombuffer(dati, np.int16).reshape(-1, ch).mean(axis=1) / 32768
        q.put(x.astype(np.float32))
        return None, pa.paContinue

    flusso = p.open(format=pa.paInt16, channels=ch, rate=sr, input=True, input_device_index=d["index"],
                    frames_per_buffer=sr // 10, stream_callback=cb)
    return sr, d["name"], flusso


def da_file(q, percorso):
    w = wave.open(percorso, "rb")
    sr, ch = w.getframerate(), w.getnchannels()

    def leggi():
        while dati := w.readframes(sr // 10):
            q.put((np.frombuffer(dati, np.int16).reshape(-1, ch).mean(axis=1) / 32768).astype(np.float32))
            time.sleep(0.1)
        q.put(None)

    threading.Thread(target=leggi, daemon=True).start()
    return sr, Path(percorso).name, None


def main():
    sys.stdout.reconfigure(encoding="utf-8", line_buffering=True)  # Shadow lo manda in voce.log
    ap = argparse.ArgumentParser()
    ap.add_argument("--dispositivo", default=None, help="parte del nome del microfono; senza, quello predefinito")
    ap.add_argument("--soglia", type=float, default=0.004, help="volume sotto cui l'ultimo secondo conta come silenzio")
    # small.en: due volte e mezzo piu' veloce di large-v3-turbo, a parita' di testo.
    ap.add_argument("--modello", default="small.en")
    ap.add_argument("--wav", default=None)
    ap.add_argument("--autotest", action="store_true")
    args = ap.parse_args()
    if args.autotest:
        return autotest()

    from scipy.signal import resample_poly

    modello, calcolo = carica_modello(args.modello)
    q = queue.Queue()
    sr, nome, _flusso = da_file(q, args.wav) if args.wav else microfono(q, args.dispositivo)
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)

    fonte = Path(os.environ["APPDATA"]) / "shadow" / "paragrafi.txt"
    percorso, mtime, segui = None, None, None
    inviato, t_invio, t_giro = None, 0.0, 0.0
    buf = np.zeros(0, np.float32)
    print(f"Ascolto: {nome} · {calcolo}. Ctrl+C per fermare.", flush=True)
    while True:
        try:
            x = q.get(timeout=0.5)  # col timeout Ctrl+C funziona anche in silenzio
        except queue.Empty:
            continue
        if x is None:
            break
        buf = np.concatenate([buf, x])[-int(FINESTRA_S * sr) :]
        if time.time() - t_giro < OGNI_S:
            continue
        t_giro = time.time()

        m = fonte.stat().st_mtime
        if m != mtime:
            # Byte e non read_text: tradurre gli a capo spezzerebbe un paragrafo su un \r isolato.
            p, unita = paragrafi(fonte.read_bytes().decode("utf-8"))
            vecchio = segui.pos if segui and p == percorso else -1
            percorso, mtime = p, m
            segui = Segui(unita)
            segui.pos = min(vecchio, len(segui.parole) - 1)
            print(f"Script: {Path(p).name} ({len(segui.parole)} parole)", flush=True)
            inviato = None

        # Sul silenzio Whisper inventa testo, magari proprio quello del prompt: meglio non chiederglielo.
        rms = float(np.sqrt(np.mean(buf[-sr:] ** 2)))
        k = None
        if rms >= args.soglia:
            y = resample_poly(buf, SR, sr).astype(np.float32)
            segs, _ = modello.transcribe(y, language="en", beam_size=1, vad_filter=True, without_timestamps=True,
                                         condition_on_previous_text=False, initial_prompt=segui.contesto() or None)
            sentito = " ".join(s.text.strip() for s in segs)
            k = segui.aggiorna(sentito)
            if k is not None and k != inviato:
                print(f"[{k}] ...{sentito[-70:]}", flush=True)
        k = inviato if k is None else k
        # Si ripete ogni 2 s: se Shadow viene riavviato, si riallinea da solo.
        if k is not None and (k != inviato or time.time() - t_invio > 2):
            sock.sendto(f"unit {k}".encode(), ("127.0.0.1", PORTA))
            inviato, t_invio = k, time.time()


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
