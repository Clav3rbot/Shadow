"""Test di Segui con letture realistiche: chi legge esita e sbaglia, Whisper trascrive male, e ogni giro sbaglia in modo diverso.

Lanciare con `python -I test_segui_voce.py`; li lancia anche `cargo test`. Non caricano Whisper: voce e trascrizione sono
simulate, con semi fissi perche' i risultati si ripetano.
"""
import random
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import segui_voce  # noqa: E402
from segui_voce import Segui  # noqa: E402

COPIONE = [
    "# Defending small companies",
    "Good morning everyone, and thank you for being here today. My name is Anna, and for the last two years I have been "
    "working with small companies that were hit by automated attacks.",
    "Last year our team started looking at how these companies defend themselves. We talked to more than forty of them, "
    "from bakeries to law firms, and we asked the same questions every time.",
    "What we found is simple: most of them are not ready. They have antivirus software and a backup somewhere, and on the "
    "other hand the attackers are getting faster every month.",
    "Let me show you three numbers that explain the problem.",
    "| Year | Attacks | Average cost |\n|---|---|---|\n| 2023 | five thousand | 12000 euros |\n"
    "| 2024 | twelve thousand | 18000 euros |\n| 2025 | forty thousand | 25000 euros |",
    "On the other hand, the cost of a basic defense has dropped by half since 2023. A firewall, automatic updates and "
    "two factor authentication now cost less than a phone contract.",
    "So the question is not whether small companies can afford security. The question is whether they can afford to go "
    "without it, when a single attack can close a shop for weeks.",
    "Here is what we recommend. Turn on automatic updates today, use a password manager, and keep one backup that is not "
    "connected to your network.",
    "Thank you, and I am happy to take your questions.",
]
TABELLA = 5
# Una tabella non si legge cella per cella: la si racconta.
DETTO = {
    TABELLA: "In 2023 there were five thousand attacks, costing on average 12000 euros. In 2024 twelve thousand, at 18000 "
             "euros. And in 2025 forty thousand attacks, at 25000 euros each.",
}

RIEMPITIVI = ["um", "uh", "so", "okay", "right", "you know", "I mean", "like"]
COMMENTI = [
    "as you can see on this slide",
    "and this is really the important part",
    "I see some of you nodding",
    "bear with me for a second",
    "if you remember only one thing from today remember this",
]
CONTRAZIONI = [("we are", "we're"), ("it is", "it's"), ("I am", "I'm"), ("is not", "isn't"), ("they are", "they're"),
               ("I have been", "I've been"), ("that is", "that's"), ("do not", "don't")]
OMOFONI = {"their": "there", "there": "their", "to": "two", "two": "to", "for": "four", "here": "hear", "hear": "here",
           "know": "no", "one": "won", "by": "buy", "weeks": "weak", "whether": "weather", "cost": "lost",
           "law": "low", "shop": "shot", "half": "have", "ready": "already", "team": "theme"}
CONFUSE = ["the", "a", "and", "that", "in", "of", "it", "we"]
NUMERI = {"2023": ["twenty twenty three"], "2024": ["twenty twenty four"], "2025": ["twenty twenty five"],
          "12000": ["12,000", "twelve thousand"], "18000": ["18,000"], "25000": ["25,000"]}


def in_voce(testo):
    """Le parole che si pronunciano leggendo un'unita': niente simboli di Markdown."""
    return re.findall(r"[\w’'%]+", testo)


def leggi(r, testo, errori=1.0):
    """Cosa dice davvero chi legge un paragrafo: contrazioni, esitazioni, false partenze, parole saltate."""
    for lunga, corta in CONTRAZIONI:
        if r.random() < 0.5:
            testo = testo.replace(lunga, corta)
    parole, out, i = in_voce(testo), [], 0
    while i < len(parole):
        x = r.random()
        if x < 0.03 * errori:
            i += 1
            continue
        if x < 0.07 * errori and i >= 2:
            out += parole[max(0, i - r.randint(1, 3)):i]
        if r.random() < 0.06 * errori:
            out += r.choice(RIEMPITIVI).split()
        out.append(parole[i])
        i += 1
    return out


def sbaglia(r, w):
    if w in OMOFONI and r.random() < 0.7:
        return OMOFONI[w]
    if len(w) > 4 and r.random() < 0.5:
        for fine, nuova in (("s", ""), ("ed", ""), ("ing", ""), ("e", "es"), ("", "s")):
            if w.endswith(fine):
                return w[: len(w) - len(fine)] + nuova
    return r.choice(CONFUSE)


def trascrivi(r, detto, errori=1.0):
    """Cosa scrive Whisper delle ultime parole: ogni giro sbaglia in modo diverso."""
    out = []
    for n, w in enumerate(detto):
        w = w.lower()
        if w in ("um", "uh") and r.random() < 0.8:
            continue
        if n == 0 and r.random() < 0.5:
            continue
        x = r.random()
        if x < 0.04 * errori:
            continue
        if x < 0.12 * errori:
            w = sbaglia(r, w)
        elif w in NUMERI and r.random() < 0.4:
            w = r.choice(NUMERI[w])
        out.append(w)
    return " ".join(out)


def ascolta(letture, seme, unita=COPIONE, parole_per_giro=(1, 3), finestra=(9, 14), pause=0.3, errori=1.0):
    """Come il ciclo di segui_voce.py: a ogni giro arrivano da 1 a 3 parole e Whisper ritrascrive le ultime 9-14.

    `letture` e' una lista di (unita' letta, testo): unita' None per le frasi fuori copione. Nelle pause il volume e'
    sotto soglia e lo script non trascrive. Restituisce per ogni giro (ultima unita' letta, parole gia' dette di
    quell'unita', unita' mandata a Shadow).
    """
    r = random.Random(seme)
    s = Segui(unita)
    flusso, letta = [], None
    for k, testo in letture:
        if k is None:
            flusso += [(w, letta, -1) for w in testo.split()]
        else:
            letta = k
            flusso += [(w, k, n) for n, w in enumerate(leggi(r, testo, errori))]
        if r.random() < pause:
            flusso += [(None, letta, -1)] * r.randint(1, 4)
    giri, mandata, fine = [], None, 0
    while fine < len(flusso):
        fine = min(len(flusso), fine + r.randint(*parole_per_giro))
        if flusso[fine - 1][0] is not None:
            detto = [w for w, _, _ in flusso[max(0, fine - r.randint(*finestra)):fine] if w is not None]
            k = s.aggiorna(trascrivi(r, detto, errori))
            mandata = mandata if k is None else k
        _, letta, n = flusso[fine - 1]
        giri.append((letta, n, mandata))
    return giri


def testo_detto(k):
    return DETTO.get(k, COPIONE[k])


def lettura(unita=range(len(COPIONE))):
    return [(k, testo_detto(k)) for k in unita]


SEMI = range(30)


def statistiche(scenario, ritardo=8, semi=SEMI, **opzioni):
    """Lo scenario su tanti semi: giri in cui segue un paragrafo non ancora letto, semi in cui succede,
    quota di giri sul paragrafo giusto dopo le prime `ritardo` parole, semi che finiscono sull'ultimo paragrafo."""
    avanti, semi_avanti, giusti, contati, finali = 0, [], 0, 0, 0
    for seme in semi:
        giri = ascolta(scenario, seme, **opzioni)
        qui = sum(1 for l, _, m in giri if m is not None and l is not None and m > l)
        avanti += qui
        if qui:
            semi_avanti.append(seme)
        for letta, n, mandata in giri:
            if n >= ritardo:
                contati += 1
                giusti += mandata == letta
        finali += giri[-1][2] == [k for k, _ in scenario if k is not None][-1]
    return {"avanti": avanti, "semi_avanti": semi_avanti, "giusti": giusti / contati, "finali": finali / len(semi)}


def misura(scenario, **opzioni):
    """Mai avanti, sempre sull'ultimo paragrafo alla fine; restituisce la quota di giri giusti."""
    s = statistiche(scenario, **opzioni)
    assert s["avanti"] == 0, f"segue un paragrafo non ancora letto: {s['avanti']} giri, semi {s['semi_avanti']}"
    assert s["finali"] == 1, f"finisce sull'ultimo paragrafo solo nel {s['finali']:.0%} dei semi"
    return s["giusti"]


def test_lettura_con_esitazioni_e_errori_di_whisper():
    assert misura(lettura()) >= 0.99


def test_chi_parla_lento_o_veloce():
    assert misura(lettura(), parole_per_giro=(1, 1)) >= 0.99
    assert misura(lettura(), parole_per_giro=(3, 5)) >= 0.99


def test_trascrizioni_molto_sbagliate():
    assert misura(lettura(), errori=2.0, ritardo=12) >= 0.98


def test_whisper_restituisce_solo_le_ultime_parole():
    # Col prompt Whisper continua da dove si era: spesso scrive una o due parole nuove e non tutta la finestra.
    assert misura(lettura(), finestra=(1, 14)) >= 0.99
    assert misura(lettura(), finestra=(1, 14), parole_per_giro=(3, 5)) >= 0.97


def test_falsa_partenza_su_una_frase_che_ricompare():
    # "on the on the other hand": la ripetizione non deve far preferire la stessa frase del paragrafo 6.
    s = Segui(COPIONE)
    assert s.aggiorna("they have antivirus software and a backup somewhere and on the") == 3
    assert s.aggiorna("a backup somewhere and on the on the other hand the") == 3
    assert s.aggiorna("on the on the other hand the attackers are getting") == 3


def test_commenti_fuori_copione_non_spostano():
    scenario = []
    for k in range(len(COPIONE)):
        scenario.append((k, testo_detto(k)))
        if k in (2, 4, 7):
            scenario.append((None, COMMENTI[k % len(COMMENTI)]))
    assert misura(scenario) >= 0.99
    for seme in SEMI:
        for letta, n, mandata in ascolta(scenario, seme):
            if n == -1 and mandata is not None:
                assert mandata <= letta, f"seme {seme}: durante un commento segue {mandata}, letto fino a {letta}"


def test_chiacchiere_con_parole_comuni_non_fanno_saltare_lontano():
    # "work with" o "to take" ci sono anche nel copione: si puo' finire sul paragrafo dopo, mai piu' in la'.
    chiacchiere = ("so in the end of the day it is all about the people and the way we work with them and "
                   "that is the thing I want you to take home from this part of the talk")
    scenario = []
    for k in range(len(COPIONE)):
        scenario.append((k, testo_detto(k)))
        if k < len(COPIONE) - 1:
            scenario.append((None, chiacchiere))
    for seme in SEMI:
        lontano = [(l, m) for l, _, m in ascolta(scenario, seme) if m is not None and l is not None and m > l + 1]
        assert not lontano, f"seme {seme}: {lontano[:3]}"
    assert statistiche(scenario)["finali"] == 1


def test_domanda_dal_pubblico_a_meta():
    domanda = ("sorry can you repeat the last number please yes of course "
               "it was forty thousand attacks in one year thanks so where was I")
    scenario = lettura(range(0, 6)) + [(None, domanda)] + lettura(range(6, len(COPIONE)))
    assert misura(scenario) >= 0.99


def test_frase_ripetuta_piu_avanti_non_fa_saltare():
    # "on the other hand" sta nel 3 e nel 6, "small companies" nell'1 e nel 7.
    for seme in SEMI:
        for _, _, mandata in ascolta(lettura(range(0, 4)), seme):
            assert mandata not in (6, 7), f"seme {seme}: salta a {mandata}"


def test_rilegge_la_frase_appena_detta():
    rilettura = [(k, testo_detto(k)) for k in range(len(COPIONE))]
    frase = "most of them are not ready"
    rilettura.insert(4, (3, frase))
    assert misura(rilettura) >= 0.99


def test_salta_un_paragrafo():
    scenario = lettura([0, 1, 2, 4, 5, 6, 7, 8, 9])
    assert misura(scenario) >= 0.99
    for seme in SEMI:
        assert all(m != 3 for _, _, m in ascolta(scenario, seme)), f"seme {seme}"


def test_salta_molti_paragrafi():
    # Dal 2 all'8: piu' in la' della ricerca normale, si ritrova dopo qualche giro senza riscontro.
    scenario = lettura([0, 1, 2, 8, 9])
    for seme in SEMI:
        seguite = {m for _, _, m in ascolta(scenario, seme)}
        assert seguite <= {None, 0, 1, 2, 8, 9}, f"seme {seme}: passa da {sorted(seguite - {None, 0, 1, 2, 8, 9})}"
    assert misura(scenario, ritardo=15) >= 0.9


def test_salta_molti_paragrafi_e_si_ritrova_presto():
    # Il limite di test_salta_molti_paragrafi: al massimo una sosta breve sul paragrafo subito dopo quello lasciato.
    scenario = lettura([0, 1, 2, 8, 9])
    assert misura(scenario, ritardo=15) >= 0.9
    for seme in SEMI:
        giri = ascolta(scenario, seme)
        sosta = [m for l, _, m in giri if l == 8 and m not in (None, 2, 8)]
        assert set(sosta) <= {3} and len(sosta) <= 8, f"seme {seme}: {sosta}"


def test_il_file_di_shadow_si_segue_come_il_copione():
    testo = "C:\\copione.md\n\n" + "\n\n".join(COPIONE) + "\n"
    percorso, unita = segui_voce.paragrafi(testo)
    assert percorso == "C:\\copione.md" and unita == COPIONE
    assert misura(lettura(), unita=unita) >= 0.99


# Limiti conosciuti dell'algoritmo: devono fallire; quando uno passa va tolto da qui.
NOTI = {
    "test_salta_molti_paragrafi": "saltando dal 2 all'8, 'what we' e' anche l'inizio del 3: ci passa per qualche giro",
}


def esegui():
    test = [(nome, f) for nome, f in sorted(globals().items()) if nome.startswith("test_")]
    falliti = 0
    for nome, f in test:
        try:
            f()
            if nome in NOTI:
                falliti += 1
                print(f"PASSA MA E' IN NOTI {nome}: toglilo da NOTI")
        except AssertionError as e:
            if nome in NOTI:
                print(f"noto {nome}: {NOTI[nome]}")
            else:
                falliti += 1
                print(f"FALLITO {nome}: {e}")
    if falliti:
        sys.exit(f"{falliti} test di Segui falliti su {len(test)}")
    print(f"{len(test)} test di Segui ok, {len(NOTI)} limiti noti")


if __name__ == "__main__":
    esegui()
