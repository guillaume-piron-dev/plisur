# Bande son de la vidéo Plisur, entièrement synthétisée (aucune musique sous droits) : nappe d'accords,
# clochettes calées sur les gestes à l'écran, cliquetis du terminal, réverbération.
#
#   python3 son.py sortie.wav
#
# Les instants viennent de montage.py (scènes : 0 ; 6,0 ; 12,5 ; 24,5 ; 33,0 ; fin 41,0 s).
import sys

import numpy as np
from scipy.io import wavfile
from scipy.signal import butter, fftconvolve, sosfilt

SR = 48000
DUREE = 41.0
N = int(SR * DUREE)
rng = np.random.default_rng(2026)
sortie = np.zeros((N, 2))


def mtof(m):
    return 440.0 * 2 ** ((m - 69) / 12)


def enveloppe(n, attaque, relache):
    e = np.ones(n)
    a, r = min(int(attaque * SR), n), min(int(relache * SR), n)
    e[:a] = np.sin(np.linspace(0, np.pi / 2, a)) ** 2
    e[n - r:] *= np.cos(np.linspace(0, np.pi / 2, r)) ** 2
    return e


def ajouter(signal, t0, pan=0.0):
    i = int(t0 * SR)
    j = min(i + len(signal), N)
    if j <= i:
        return
    g, d = np.cos((pan + 1) * np.pi / 4), np.sin((pan + 1) * np.pi / 4)
    sortie[i:j, 0] += signal[: j - i] * g
    sortie[i:j, 1] += signal[: j - i] * d


def nappe(notes, t0, t1, amp=0.05):
    n = int((t1 - t0) * SR)
    t = np.arange(n) / SR
    for k, m in enumerate(notes):
        f = mtof(m)
        voix = np.zeros(n)
        for desacc in (-0.0025, 0.0, 0.0031):
            phase = rng.uniform(0, 2 * np.pi)
            voix += np.sin(2 * np.pi * f * (1 + desacc) * t + phase)
        voix += 0.18 * np.sin(2 * np.pi * 2 * f * t)
        vib = 1 + 0.25 * np.sin(2 * np.pi * (0.07 + 0.013 * k) * t + k)  # respiration lente
        poids = amp * (0.55 if m < 45 else 1.0) * (0.7 if m > 72 else 1.0) / 3
        ajouter(voix * vib * poids * enveloppe(n, 1.6, 1.8), t0, pan=((k % 5) - 2) * 0.22)


def cloche(m, t0, amp=0.12, duree=3.5, pan=0.0):
    n = int(duree * SR)
    t = np.arange(n) / SR
    f = mtof(m)
    s = np.zeros(n)
    for rapport, poids, decr in ((1, 1.0, 1.6), (2.0, 0.35, 0.9), (2.76, 0.22, 0.6), (5.4, 0.08, 0.3)):
        s += poids * np.sin(2 * np.pi * f * rapport * t) * np.exp(-t / decr)
    s *= enveloppe(n, 0.004, 0.3)
    ajouter(s * amp, t0, pan)


def clic(t0, amp=0.05):
    n = int(0.03 * SR)
    bruit = rng.standard_normal(n) * np.exp(-np.arange(n) / (0.004 * SR))
    sos = butter(2, [2200, 6000], btype="band", fs=SR, output="sos")
    ajouter(sosfilt(sos, bruit) * amp, t0, pan=rng.uniform(-0.3, 0.3))


def souffle(t0, t1, amp=0.05, montee=True):
    n = int((t1 - t0) * SR)
    bruit = rng.standard_normal(n)
    sos = butter(2, [300, 2600], btype="band", fs=SR, output="sos")
    x = sosfilt(sos, bruit)
    forme = np.linspace(0, 1, n) ** 2 if montee else np.linspace(1, 0, n) ** 2
    ajouter(x * forme * enveloppe(n, 0.2, 0.15) * amp, t0)


# accords (numéros MIDI) et instants des scènes
REB_MAJ9 = [37, 49, 56, 60, 65, 75]
SIB_MIN9 = [34, 46, 53, 61, 72]
SOLB_MAJ7 = [42, 49, 53, 58, 65]
LAB_SUS2 = [44, 51, 58, 60, 68]
nappe(REB_MAJ9, 0.0, 6.6)
nappe(SIB_MIN9, 5.8, 13.1, amp=0.045)
nappe(SOLB_MAJ7, 12.2, 18.2)
nappe(REB_MAJ9, 17.4, 25.0)
nappe(LAB_SUS2, 24.2, 33.6, amp=0.04)
nappe(REB_MAJ9, 32.8, 41.0, amp=0.055)

# 1. la constellation se dessine : une note par lien
for t, m, p in ((0.67, 80, -0.5), (1.33, 82, -0.25), (2.0, 85, 0.0), (2.67, 87, 0.25), (3.33, 89, 0.5)):
    cloche(m, t, amp=0.05, duree=2.5, pan=p)
# 2. le problème : l'intrus lit les fichiers
for k in range(6):
    clic(8.33 + 0.4 * k, amp=0.035)
souffle(8.0, 11.2, amp=0.02)
# 3. les fichiers entrent dans le fermoir
souffle(14.8, 17.6, amp=0.045)
cloche(73, 17.63, amp=0.13, duree=4.5)
cloche(77, 21.13, amp=0.08, duree=3.0, pan=-0.2)
cloche(80, 22.47, amp=0.08, duree=3.0, pan=0.2)
# 4. le terminal
for k in range(11):
    clic(25.03 + k * 0.067, amp=0.03)
for k in range(9):
    clic(26.03 + 0.467 * k, amp=0.04)
cloche(80, 29.77, amp=0.07, duree=2.5)
cloche(85, 29.95, amp=0.07, duree=3.0)
# 5. le médaillon et le nom
souffle(34.4, 36.2, amp=0.03)
for m, d in ((73, 0.0), (77, 0.05), (80, 0.1)):
    cloche(m, 36.2 + d, amp=0.075, duree=4.5)

# réverbération (deux réponses impulsionnelles décorrélées), puis niveau et fondus
ir_n = int(2.8 * SR)
decr = np.exp(-np.arange(ir_n) / (0.75 * SR))
humide = np.zeros_like(sortie)
for c in range(2):
    ir = rng.standard_normal(ir_n) * decr
    ir /= np.sqrt(np.sum(ir ** 2))
    humide[:, c] = fftconvolve(sortie[:, c], ir)[:N]
mix = 0.72 * sortie + 0.45 * humide
mix *= enveloppe(N, 0.8, 1.6)[:, None]
rms = np.sqrt(np.mean(mix ** 2))
mix *= 10 ** (-19 / 20) / rms  # environ -19 dBFS efficaces
mix = np.tanh(mix * 1.1) / np.tanh(1.1)  # limiteur doux
crete = np.max(np.abs(mix))
if crete > 10 ** (-1 / 20):
    mix *= 10 ** (-1 / 20) / crete
wavfile.write(sys.argv[1] if len(sys.argv) > 1 else "son.wav", SR, (mix * 32767).astype(np.int16))
print(f"son : {DUREE} s, efficace {20 * np.log10(np.sqrt(np.mean(mix ** 2))):.1f} dBFS, crête {20 * np.log10(np.max(np.abs(mix))):.1f} dBFS")
