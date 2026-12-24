"""Lancer : python -I -X utf8 -B revues/outils/emulation_poly1305_soft.py [tirages, 100 000 par défaut]
poly1305 0.9.1, moteur logiciel (src/backend/soft.rs, port de poly1305-donna en limbes de 26 bits) et
compute_unpadded (src/lib.rs), refaits entier pour entier avec un contrôle de chaque débordement de u32 et de u64
(le code utilise + et * ordinaires, qui déborderaient sans bruit dans un binaire optimisé), comparés à une référence
de la RFC 8439 (§ 2.5) écrite à part et ancrée sur son vecteur de la § 2.5.2. La réduction finale est aussi essayée
seule, sur des accumulateurs proches de p et au-delà, dans les bornes que compute_block garantit ; ces bornes sont
calculées au pire, par intervalles, jusqu'à un point fixe."""
import random, sys
P = 2**130 - 5
M32, M64 = 2**32 - 1, 2**64 - 1
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)
class Deborde(Exception): pass
def u32(x):
    if not 0 <= x <= M32: raise Deborde(f"u32 : {x}")
    return x
def u64(x):
    if not 0 <= x <= M64: raise Deborde(f"u64 : {x}")
    return x
le = lambda b, i: int.from_bytes(b[i:i + 4], "little")

# ---------- référence, RFC 8439 § 2.5 ----------
def ref(key, msg):
    r = int.from_bytes(key[:16], "little") & 0x0ffffffc0ffffffc0ffffffc0fffffff
    s = int.from_bytes(key[16:], "little"); a = 0
    for i in range(0, len(msg), 16):
        n = int.from_bytes(msg[i:i + 16] + b"\x01", "little"); a = (a + n) * r % P
    return ((a + s) % 2**128).to_bytes(16, "little")
k = bytes.fromhex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b")
if ref(k, b"Cryptographic Forum Research Group").hex() != "a8061dc1305136c6c22b8baf0c0127a9": ecart("RFC 8439 § 2.5.2")

# ---------- la crate ----------
class State:
    def __init__(s, key):
        s.r = [le(key, 0) & 0x3ff_ffff, (le(key, 3) >> 2) & 0x3ff_ff03, (le(key, 6) >> 4) & 0x3ff_c0ff,
               (le(key, 9) >> 6) & 0x3f0_3fff, (le(key, 12) >> 8) & 0x00f_ffff]
        s.h = [0] * 5; s.pad = [le(key, 16), le(key, 20), le(key, 24), le(key, 28)]
    def compute_block(s, block, partial):
        hibit = 0 if partial else 1 << 24
        r0, r1, r2, r3, r4 = s.r
        s1, s2, s3, s4 = (u32(x * 5) for x in (r1, r2, r3, r4))
        h0, h1, h2, h3, h4 = s.h
        h0 = u32(h0 + (le(block, 0) & 0x3ff_ffff)); h1 = u32(h1 + ((le(block, 3) >> 2) & 0x3ff_ffff))
        h2 = u32(h2 + ((le(block, 6) >> 4) & 0x3ff_ffff)); h3 = u32(h3 + ((le(block, 9) >> 6) & 0x3ff_ffff))
        h4 = u32(h4 + ((le(block, 12) >> 8) | hibit))
        def somme(*t):
            acc = 0
            for a, b in t: acc = u64(acc + u64(a * b))
            return acc
        d0 = somme((h0, r0), (h1, s4), (h2, s3), (h3, s2), (h4, s1))
        d1 = somme((h0, r1), (h1, r0), (h2, s4), (h3, s3), (h4, s2))
        d2 = somme((h0, r2), (h1, r1), (h2, r0), (h3, s4), (h4, s3))
        d3 = somme((h0, r3), (h1, r2), (h2, r1), (h3, r0), (h4, s4))
        d4 = somme((h0, r4), (h1, r3), (h2, r2), (h3, r1), (h4, r0))
        c = (d0 >> 26) & M32; h0 = d0 & M32 & 0x3ff_ffff; d1 = u64(d1 + c)
        c = (d1 >> 26) & M32; h1 = d1 & M32 & 0x3ff_ffff; d2 = u64(d2 + c)
        c = (d2 >> 26) & M32; h2 = d2 & M32 & 0x3ff_ffff; d3 = u64(d3 + c)
        c = (d3 >> 26) & M32; h3 = d3 & M32 & 0x3ff_ffff; d4 = u64(d4 + c)
        if d4 >> 26 > M32: raise Deborde("troncature de d4 >> 26")
        c = (d4 >> 26) & M32; h4 = d4 & M32 & 0x3ff_ffff
        h0 = u32(h0 + u32(c * 5)); c = h0 >> 26; h0 &= 0x3ff_ffff; h1 = u32(h1 + c)
        if any(x >> 26 > M32 for x in (d0, d1, d2, d3)): raise Deborde("troncature d'une retenue")
        s.h = [h0, h1, h2, h3, h4]
    def finalize(s):
        h0, h1, h2, h3, h4 = s.h
        c = h1 >> 26; h1 &= 0x3ff_ffff; h2 = u32(h2 + c)
        c = h2 >> 26; h2 &= 0x3ff_ffff; h3 = u32(h3 + c)
        c = h3 >> 26; h3 &= 0x3ff_ffff; h4 = u32(h4 + c)
        c = h4 >> 26; h4 &= 0x3ff_ffff; h0 = u32(h0 + u32(c * 5))
        c = h0 >> 26; h0 &= 0x3ff_ffff; h1 = u32(h1 + c)
        w = lambda x: x & M32                                    # wrapping_add / wrapping_sub
        g0 = w(h0 + 5); c = g0 >> 26; g0 &= 0x3ff_ffff
        g1 = w(h1 + c); c = g1 >> 26; g1 &= 0x3ff_ffff
        g2 = w(h2 + c); c = g2 >> 26; g2 &= 0x3ff_ffff
        g3 = w(h3 + c); c = g3 >> 26; g3 &= 0x3ff_ffff
        g4 = w(w(h4 + c) - (1 << 26))
        mask = w((g4 >> 31) - 1)
        g0, g1, g2, g3, g4 = (x & mask for x in (g0, g1, g2, g3, g4)); mask = ~mask & M32
        h0, h1, h2, h3, h4 = ((h & mask) | g for h, g in zip((h0, h1, h2, h3, h4), (g0, g1, g2, g3, g4)))
        h0 = (h0 | (h1 << 26)) & M32; h1 = ((h1 >> 6) | (h2 << 20)) & M32
        h2 = ((h2 >> 12) | (h3 << 14)) & M32; h3 = ((h3 >> 18) | (h4 << 8)) & M32
        f = u64(h0 + s.pad[0]); h0 = f & M32
        f = u64(h1 + s.pad[1] + (f >> 32)); h1 = f & M32
        f = u64(h2 + s.pad[2] + (f >> 32)); h2 = f & M32
        f = u64(h3 + s.pad[3] + (f >> 32)); h3 = f & M32
        return b"".join(x.to_bytes(4, "little") for x in (h0, h1, h2, h3))
def compute_unpadded(key, data):
    st = State(key); n = len(data) // 16 * 16
    for i in range(0, n, 16): st.compute_block(data[i:i + 16], False)
    if len(data) > n:
        b = bytearray(16); rest = data[n:]; b[:len(rest)] = rest; b[len(rest)] = 1
        st.compute_block(bytes(b), True)
    return st.finalize()

# ---------- bornes au pire, par intervalles, itérées jusqu'à un point fixe ----------
def bornes():
    R = [0x3ff_ffff, 0x3ff_ff03, 0x3ff_c0ff, 0x3f0_3fff, 0x00f_ffff]   # r au plus après le masquage de la clé
    S = [0] + [5 * x for x in R[1:]]
    Mm = [0x3ff_ffff] * 4 + [(M32 >> 8) | (1 << 24)]                   # mot de message au plus, avec le bit 2^128
    H, pire = [0] * 5, 0
    for _ in range(100):
        h = [H[i] + Mm[i] for i in range(5)]
        coef = [[R[0], S[4], S[3], S[2], S[1]], [R[1], R[0], S[4], S[3], S[2]], [R[2], R[1], R[0], S[4], S[3]],
                [R[3], R[2], R[1], R[0], S[4]], [R[4], R[3], R[2], R[1], R[0]]]
        d = [sum(h[j] * coef[i][j] for j in range(5)) for i in range(5)]
        for i in range(1, 5): d[i] += d[i - 1] >> 26
        c4 = d[4] >> 26
        h0 = 0x3ff_ffff + 5 * c4
        nouveau = [0x3ff_ffff, 0x3ff_ffff + (h0 >> 26), 0x3ff_ffff, 0x3ff_ffff, 0x3ff_ffff]
        pire = max([pire] + h + [5 * c4, h0] + [x for x in d])
        if max(h) > M32 or 5 * c4 > M32 or h0 > M32 or max(d) > M64 or any((x >> 26) > M32 for x in d): return None, pire
        if nouveau == H: return H, pire
        H = nouveau
    return None, pire
H_pire, pire = bornes()
if H_pire is None: ecart("bornes au pire : débordement possible")
rng = random.Random(23122026)
N = int(sys.argv[1]) if len(sys.argv) > 1 else 100_000
if compute_unpadded(k, b"Cryptographic Forum Research Group") != ref(k, b"Cryptographic Forum Research Group"): ecart("vecteur, crate")
extremes = [bytes(32), b"\xff" * 32, b"\xff" * 16 + bytes(16), bytes(16) + b"\xff" * 16]
for n in range(N):
    try:
        key = extremes[n] if n < len(extremes) else rng.choice([rng.randbytes(32), b"\xff" * 16 + rng.randbytes(16)])
        L = rng.choice([0, 1, 15, 16, 17, 31, 32, 33, rng.randrange(0, 300)])
        msg = rng.choice([rng.randbytes(L), b"\xff" * L, bytes(L)])
        if compute_unpadded(key, msg) != ref(key, msg): ecart(f"étiquette, clé {key.hex()}, {L} octets")
        # réduction finale seule : accumulateurs dans les bornes de compute_block (h1 < 2^26 + 2^6 au plus)
        st = State(key)
        st.h = [rng.randrange(2**26), rng.randrange(2**26 + 64), rng.randrange(2**26), rng.randrange(2**26), rng.randrange(2**26)]
        if rng.random() < 0.3: st.h = [rng.randrange(2**26 - 8, 2**26), 2**26 - 1, 2**26 - 1, 2**26 - 1, 2**26 - 1]
        hv = sum(x << (26 * i) for i, x in enumerate(st.h)); pad = sum(x << (32 * i) for i, x in enumerate(st.pad))
        if st.finalize() != ((hv % P + pad) % 2**128).to_bytes(16, "little"): ecart(f"réduction finale, h = {hv:#x}")
    except Deborde as e:
        ecart(f"débordement ({e}), tirage {n}")
    if ecarts > 5: break
print(f"poly1305 (moteur logiciel) : vecteur de la RFC 8439 § 2.5.2 ; {N} tirages (étiquettes contre la référence, dont "
      f"clés et messages extrêmes ; réduction finale seule près de p et au-delà) ; aucun débordement contrôlé ; "
      f"bornes au pire : h1 < {H_pire[1] + 1 if H_pire else '?'}, plus grande valeur intermédiaire < 2^{pire.bit_length()} ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
