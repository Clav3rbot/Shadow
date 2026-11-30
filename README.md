<div align="center">

<img src="assets/shadow.png" width="96" alt="">

# Shadow

**Il tuo copione sullo schermo, invisibile a chi guarda.**

Un teleprompter per Windows che resta fuori dalle condivisioni dello schermo, dalle registrazioni e dagli
screenshot. Mentre parli scorre da solo seguendo la tua voce, e accanto c'è ChatGPT, invisibile anche lui.

[![Rust](https://img.shields.io/badge/Rust-2024-b7410e?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![egui](https://img.shields.io/badge/egui-eframe-4b6bfb)](https://github.com/emilk/egui)
[![Windows 10 2004+](https://img.shields.io/badge/Windows-10%202004%2B-0078d4)](#limiti-noti)
[![faster-whisper](https://img.shields.io/badge/faster--whisper-voce-ffb000)](https://github.com/SYSTRAN/faster-whisper)
[![Licenza MIT](https://img.shields.io/badge/licenza-MIT-10784f)](LICENSE)

<br>

<img src="docs/schermate/condivisione.png" alt="La stessa schermata due volte: a sinistra, sul tuo schermo, Shadow mostra il copione sopra la slide; a destra, nella condivisione, c'è solo la slide">

<sub>A sinistra della linea quello che vedi tu, a destra quello che vede chi guarda la condivisione: due catture vere
della stessa scena. La slide e il copione (<a href="docs/esempio.md"><code>docs/esempio.md</code></a>) sono
inventati.</sub>

</div>

> **In English.** Shadow is a teleprompter for Windows that does not show up in screen shares, recordings or
> screenshots. It renders a Markdown script on a translucent always-on-top card, follows your voice with
> faster-whisper and scrolls to the paragraph you are reading, and keeps a ChatGPT window at hand that is hidden
> from capture too. Written in Rust with egui. **The interface and the docs are in Italian.** MIT license.

## Cosa fa

👻 **Invisibile in condivisione.** Zoom, Teams, Meet, OBS e lo Strumento di cattura vedono quello che c'è sotto, non
Shadow. Non compare nella barra delle applicazioni né in Alt+Tab, e il puntatore sopra la finestra resta sempre la
freccia, perché chi guarda il puntatore lo vede.

<table>
<tr>
<td width="300"><img src="docs/schermate/voce.gif" width="280" alt="Segui la voce: la barra blu passa da un paragrafo al successivo, quelli già letti diventano grigi e il copione scorre"></td>
<td>

🎙️ **Segue la voce.** Premi Ctrl+Alt+V da qualunque finestra e leggi: Shadow porta in cima il paragrafo che stai
leggendo, lo segna con una barra blu e ingrigisce quelli già letti. Se salti una frase, dopo qualche secondo ti
ritrova più avanti.

📝 **Markdown, tabelle comprese.** Titoli, grassetti, elenchi e tabelle che vanno a capo anche in una finestra
stretta. Le righe `%% ... %%` (i commenti di Obsidian) diventano etichette piccole e grigie, come "Slide 2".

</td>
</tr>
<tr>
<td width="300"><img src="docs/schermate/tema.gif" width="280" alt="Tema automatico: lo sfondo passa da scuro a chiaro e Shadow cambia tema da solo"></td>
<td>

🌗 **Leggibile su qualunque sfondo.** In Auto il tema segue quello che c'è sotto la finestra: chiaro sopra una
slide bianca, scuro sopra una scura. Lo slider decide quanto il fondo copre, e se il testo non si leggerebbe più
Shadow lo alza da solo.

🖱️ **Ci clicchi attraverso.** Fuori dalla card i clic passano alla finestra sotto; sopra la card scorri, ingrandisci
il testo e trascini la finestra.

</td>
</tr>
<tr>
<td width="300"><img src="docs/schermate/opzioni.png" width="280" alt="Opzioni: microfono e modello per la voce, microfono e uscita audio per ChatGPT, scorciatoie"></td>
<td>

💬 **ChatGPT a portata di mano.** Un pulsante apre ChatGPT in una finestra sua, esclusa dalla cattura come Shadow.
Il login resta fra un avvio e l'altro.

⚙️ **Poche opzioni, tutte in una pagina.** Il microfono e il modello per la voce, il microfono e l'uscita audio di
ChatGPT scelti per nome, le scorciatoie. Tema, sfondo e dimensione del testo si cambiano dalle barre e restano
fra un avvio e l'altro.

</td>
</tr>
</table>

## Requisiti

- Windows 10 versione 2004 o successiva.
- [Rust](https://rustup.rs) 1.85 o successivo, solo se compili da te.
- Per ChatGPT: il runtime WebView2 di Edge, già presente in Windows 11 e nei Windows 10 aggiornati.
- Per seguire la voce: Python 3 (il comando `python` deve funzionare) e questi pacchetti:

  ```powershell
  pip install numpy scipy faster-whisper pyaudiowpatch
  pip install nvidia-cublas-cu12   # facoltativo: Whisper sulla GPU NVIDIA invece che sulla CPU
  ```

## Messa in funzione

Scarica `shadow.exe` dall'[ultima release](https://github.com/Clav3rbot/Shadow/releases/latest), oppure compilalo:

```powershell
cargo build --release
target\release\shadow.exe docs\esempio.md
```

Puoi anche aprire `shadow.exe` e trascinarci dentro un file Markdown. Al riavvio riapre l'ultimo file, nella stessa
posizione. `segui_voce.py` è dentro l'exe: per usare Shadow altrove basta copiare `shadow.exe`, più Python e i
pacchetti se vuoi la voce.

Per controllare che la finestra sia davvero esclusa dalla cattura, con Shadow aperto:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File check.ps1
```

In basso a sinistra Shadow mostra lo stato: **Nascosto** se è esclusa dalla cattura, **Visibile** in ambra se
Windows non lo permette.

## Il copione

Un normale file Markdown. Per seguire la voce Shadow lo divide in paragrafi, separati da righe vuote: scrivi un
paragrafo per ogni pezzo che leggi tutto d'un fiato. Le note fra `%%` restano fuori dalla lettura.

```markdown
%% Slide 2 · The problem %%

Field technicians still write their reports at the end of the day, from memory.

**Kestrel** turns a voice note into a structured report while the technician is still on site.
```

## Segui la voce

```mermaid
flowchart LR
  M["microfono"] --> W["faster-whisper<br>gli ultimi 5 secondi"]
  W --> A["segui_voce.py<br>trova il punto nel copione"]
  A -- "UDP 127.0.0.1:47123" --> S["Shadow<br>scorre al paragrafo"]
```

Il pulsante del microfono (o Ctrl+Alt+V) avvia `segui_voce.py`. Ogni 0,7 secondi lo script ritrascrive gli ultimi
5 secondi di audio, dando a Whisper come suggerimento il testo del copione appena letto, e allinea le ultime
parole sentite al copione con un punteggio che sopporta parole sbagliate, saltate o in più. Prima prova a
proseguire, fra le 20 parole prima e le 15 dopo il punto in cui eri: nel paragrafo in corso basta una parola nuova,
per entrare nel successivo ne servono due sue, e le parole che si dicono comunque («the», «and») contano meno. Solo
se proseguire non spiega niente cerca nel resto del copione, e salta solo con molte parole a favore: una frase che
ricompare più avanti non lo fa saltare. Quando si sposta manda a Shadow il numero del paragrafo. Sul silenzio non
trascrive nulla, perché lì Whisper inventa testo.

- Il modello di default è `small.en`; nelle opzioni ci sono anche `medium.en`, `small`, `medium` e
  `large-v3-turbo`. Il primo uso lo scarica da Hugging Face. Con una GPU NVIDIA e `nvidia-cublas-cu12` gira su CUDA,
  altrimenti sulla CPU, con più ritardo.
- L'output dello script finisce in `%APPDATA%\shadow\voce.log`: se l'ascolto si ferma, accanto al microfono compare
  un `!` rosso.
- Per provarlo senza Shadow, o con un altro microfono, c'è `segui_voce.bat`:

  ```powershell
  python -I segui_voce.py --dispositivo "parte del nome del microfono" --soglia 0.004
  python -I segui_voce.py --wav prova.wav     # un file al posto del microfono, in tempo reale
  python -I segui_voce.py --autotest          # controlla l'allineamento, senza audio
  ```

## ChatGPT

Il pulsante con il fumetto apre https://chatgpt.com in un WebView2 dentro il processo di Shadow: per questo può
essere esclusa dalla cattura, cosa che con un browser esterno non si può fare. Chiuderla la nasconde soltanto, e i
dati del login stanno in `%APPDATA%\shadow\webview`.

Microfono e uscita audio della pagina si scelgono nelle opzioni, per nome. Con un mixer virtuale come
[Voicemeeter](https://vb-audio.com/Voicemeeter/) la dettatura di ChatGPT può ascoltare l'audio della chiamata, e la
voce di ChatGPT non finisce nella chiamata. Se il microfono scelto non c'è, la dettatura non parte invece di ripiegare su
quello predefinito.

## Comandi

| Comando | Cosa fa |
|---|---|
| Ctrl+Alt+V | segui la voce, da qualunque finestra |
| Ctrl + rotella, Ctrl + e Ctrl − | dimensione del solo testo del copione |
| clic sulla percentuale | torna al 100% |
| F5 | ricarica il file |
| Auto / Chiaro / Scuro | cambia tema, un clic alla volta |
| barra del titolo, angolo in basso a destra | sposta e ridimensiona |

Con un Logitech G502 e G HUB aperto, anche il tasto DPI accanto al clic sinistro avvia e ferma la voce.

## Opzioni e file

Tutto sta in `%APPDATA%\shadow`: `opzioni.txt` (tema, sfondo, zoom, dispositivi, una `chiave=valore` per riga),
`finestra.txt` (posizione e dimensioni), `last.txt` (l'ultimo file aperto), `paragrafi.txt` (i suoi paragrafi,
come li numera Shadow, per `segui_voce.py`), `voce.log` e `webview\`.

Le variabili d'ambiente vincono su `opzioni.txt`:

| Variabile | Valori |
|---|---|
| `SHADOW_THEME` | `light`, `dark`; altrimenti Auto |
| `SHADOW_OPACITY` | da `0.25` a `1`, quanto copre il fondo |
| `SHADOW_ZOOM` | ingrandimento del testo, `1.2` di default |
| `SHADOW_MIC`, `SHADOW_SPEAKER` | microfono e uscita audio di ChatGPT |
| `SHADOW_NO_HIDE` | se presente, la finestra resta catturabile |
| `SHADOW_DEBUG` | stampa le misure dello sfondo e i cambi di tema |

## Come funziona

- **Esclusione dalla cattura.** `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` su ogni finestra del processo,
  ripassata a ogni frame: un menu o un tooltip nasce senza esclusione e altrimenti finirebbe nella condivisione.
- **Trasparenza vera.** La finestra è layered e riceve ogni frame con `UpdateLayeredWindow`, con l'alpha per
  pixel letto da OpenGL: testo pieno su fondo semitrasparente. Windows usa lo stesso alpha per decidere dove la
  finestra prende il mouse, per questo fuori dalla card i clic passano oltre.
- **Tema automatico.** Un thread legge i pixel dello schermo dentro i bordi della finestra. Siccome la finestra è
  esclusa dalla cattura, quei pixel sono quello che c'è dietro il testo. Dalla luminosità sceglie il tema, con
  un'isteresi per non lampeggiare; da quanto è movimentato lo sfondo, l'opacità minima per leggere.

## Limiti noti

- Solo Windows. Prima della versione 2004 di Windows 10 l'esclusione non esiste e Shadow resta visibile in
  condivisione.
- L'esclusione vale per le catture fatte via software. Una fotocamera puntata sullo schermo vede tutto.
- Segui la voce capisce solo l'inglese: lo script chiede a Whisper la trascrizione in inglese e confronta solo
  parole senza accenti.
- Il tasto del mouse funziona solo con il G502 e G HUB aperto: un altro mouse manda pacchetti diversi.
- Alcuni antivirus bloccano il microfono ai processi avviati da un exe che non conoscono. Kaspersky lo fa con
  `python.exe` lanciato da Shadow: se la voce non parte e `voce.log` resta vuoto, metti `shadow.exe` fra le
  applicazioni attendibili, e rifallo dopo ogni nuova build.

## Sviluppo

```powershell
cargo test                             # tabelle, paragrafi, tema e opacità, e i test qui sotto
python -I segui_voce.py --autotest     # allineamento della voce
python -I test_segui_voce.py           # letture simulate con esitazioni, errori di Whisper, salti e commenti
```

## Licenza

[MIT](LICENSE)
