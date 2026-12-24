"""Lancer : python -I -X utf8 -B revues/outils/emulation_ml_kem_echantillons.py.
Suite : SamplePolyCBD, l'analyse de SampleNTT et ByteEncode / ByteDecode d'ml-kem 0.3.7 et module-lattice 0.2.7,
refaits entier pour entier et comparés aux algorithmes 4 à 8 de la FIPS 203."""
import random, math, sys
Q = 3329
rng = random.Random(231220261)
ecarts = 0
def bits_le(bs): return [(b >> i) & 1 for b in bs for i in range(8)]
# SamplePolyCBD
for eta in (2, 3):
    for _ in range(3000):
        B = bytes(rng.randrange(256) for _ in range(64 * eta))
        ones = 0
        for k in range(8): ones |= 1 << (k * eta)
        field = (1 << eta) - 1
        f = []
        for c in range(64):
            chunk = B[c*eta:(c+1)*eta]
            t = 0
            for b in reversed(chunk): t = (t << 8) | b
            d = sum((t >> k) & ones for k in range(eta))
            for j in range(4):
                x = (d >> (2*eta*j)) & field; y = (d >> (2*eta*j + eta)) & field
                f.append((x - y) % Q)
        b = bits_le(B)
        ref = [(sum(b[2*i*eta + j] for j in range(eta)) - sum(b[2*i*eta + eta + j] for j in range(eta))) % Q for i in range(256)]
        if f != ref: ecarts += 1
print("SamplePolyCBD, eta 2 et 3, 6 000 tirages :", ecarts)
# SampleNTT : analyse des triplets, lecture 3 blocs puis 1
e = 0
for _ in range(2000):
    stream = bytes(rng.randrange(256) for _ in range(168 * 12))
    # code : 504 octets puis blocs de 168
    co = []; pos = 0
    def rej(block):
        for i in range(0, len(block) - len(block) % 3, 3):
            if len(co) == 256: break
            b0, b1, b2 = block[i:i+3]
            d1 = b0 + ((b1 & 0xf) << 8); d2 = (b1 >> 4) + (b2 << 4)
            if d1 < Q: co.append(d1)
            if d2 < Q and len(co) < 256: co.append(d2)
    rej(stream[:504]); pos = 504
    while len(co) < 256: rej(stream[pos:pos+168]); pos += 168
    ref = []; i = 0
    while len(ref) < 256:
        C = stream[i:i+3]; i += 3
        d1 = C[0] + 256 * (C[1] % 16); d2 = C[1] // 16 + 16 * C[2]
        if d1 < Q: ref.append(d1)
        if d2 < Q and len(ref) < 256: ref.append(d2)
    if co != ref: e += 1
print("SampleNTT (analyse), 2 000 flots :", e); ecarts += e
# ByteEncode / ByteDecode
e = 0
for d in (1, 4, 10, 11, 12):
    unit = d * 8 // math.gcd(d, 8); vstep = unit // d; bstep = unit // 8
    m = (1 << d) if d < 12 else Q
    for _ in range(800):
        F = [rng.randrange(m) for _ in range(256)]
        out = bytearray()
        for c in range(0, 256, vstep):
            x = 0
            for j, v in enumerate(F[c:c+vstep]): x |= v << (d * j)
            out += x.to_bytes(16, 'little')[:bstep]
        b = [(F[i] >> j) & 1 for i in range(256) for j in range(d)]
        ref = bytes(sum(b[8*i + j] << j for j in range(8)) for i in range(32 * d))
        if bytes(out) != ref: e += 1
        # décodage, avec octets quelconques pour d = 12 (réduction modulo q)
        raw = bytes(rng.randrange(256) for _ in range(32 * d))
        vals = []
        for c in range(0, 32 * d, bstep):
            x = int.from_bytes(raw[c:c+bstep] + bytes(16 - bstep), 'little')
            for j in range(vstep):
                v = (x >> (d * j)) & ((1 << d) - 1)
                if d == 12: v = v - (Q if v >= Q else 0)
                vals.append(v)
        bb = bits_le(raw)
        refd = [sum(bb[i*d + j] << j for j in range(d)) for i in range(256)]
        if d == 12: refd = [v % Q for v in refd]
        if vals != refd: e += 1
print("ByteEncode et ByteDecode, d = 1, 4, 10, 11, 12 :", e); ecarts += e
print("écarts :", ecarts)
sys.exit(1 if ecarts else 0)
