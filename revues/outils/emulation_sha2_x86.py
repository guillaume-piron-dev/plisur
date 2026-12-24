"""Lancer : python -I -X utf8 -B revues/outils/emulation_sha2_x86.py <consts.rs> [messages, 800 par défaut]
(<consts.rs> : src/consts.rs de sha2 0.11.3, à prendre dans le registre de Cargo).
sha2 0.11.3 refait en Python pour les moteurs que Plisur emploie sur x86 : le logiciel (soft/compact.rs et
soft/unroll.rs, SHA-256 et SHA-512), SHA-NI pour SHA-256 (sha256/x86_sha.rs) et AVX2 pour SHA-512
(sha512/x86_avx2.rs, avec son chemin à un bloc et son chemin à deux blocs). Les intrinsèques sont écrites d'après le
manuel d'Intel (SHA256RNDS2, SHA256MSG1, SHA256MSG2 d'après leur pseudo-code ; PSHUFB, PALIGNR et les autres d'après
le guide des intrinsèques). Les constantes de consts.rs sont recalculées d'après la FIPS 180-4 (racines cubiques et
carrées des premiers nombres premiers ; vecteurs initiaux de SHA-512/224 et SHA-512/256 par la fonction de génération
de la § 5.3.6). Les empreintes sont comparées à hashlib pour SHA-224, 256, 384, 512, 512/224 et 512/256."""
import hashlib, random, re, sys
M32, M64, M128 = 2**32 - 1, 2**64 - 1, 2**128 - 1
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)

# ---------- constantes, lues et recalculées ----------
texte = open(sys.argv[1], encoding="utf-8").read()
def tab(nom): return [int(x, 16) for x in re.findall(r"0x([0-9a-fA-F_]+)", re.search(rf"(?:const|static) {nom}\b[^=]*=\s*\[([^\]]*)\]", texte).group(1).replace("_", ""))]
RK256, RK512 = tab("SHA256_RK"), tab("SHA512_RK")
H = {n: tab(n) for n in ("H256_224", "H256_256", "H512_224", "H512_256", "H512_384", "H512_512")}
def premiers(n):
    p, k = [], 2
    while len(p) < n:
        if all(k % q for q in p if q * q <= k): p.append(k)
        k += 1
    return p
def racine(x, k):  # partie entière de la racine k-ième
    r = int(round(x ** (1.0 / k)))
    while r ** k > x: r -= 1
    while (r + 1) ** k <= x: r += 1
    return r
def frac(p, k, bits): return racine(p << (k * bits), k) & ((1 << bits) - 1)
P80 = premiers(80)
if RK256 != [frac(p, 3, 32) for p in P80[:64]]: ecart("SHA256_RK")
if RK512 != [frac(p, 3, 64) for p in P80]: ecart("SHA512_RK")
if H["H256_256"] != [frac(p, 2, 32) for p in P80[:8]]: ecart("H256_256")
if H["H256_224"] != [frac(p, 2, 64) & M32 for p in P80[8:16]]: ecart("H256_224")
if H["H512_512"] != [frac(p, 2, 64) for p in P80[:8]]: ecart("H512_512")
if H["H512_384"] != [frac(p, 2, 64) for p in P80[8:16]]: ecart("H512_384")

# ---------- référence et logiciel ----------
rotr32 = lambda x, n: ((x >> n) | (x << (32 - n))) & M32
rotr64 = lambda x, n: ((x >> n) | (x << (64 - n))) & M64
s256 = dict(sig0=lambda w: rotr32(w, 7) ^ rotr32(w, 18) ^ (w >> 3), sig1=lambda w: rotr32(w, 17) ^ rotr32(w, 19) ^ (w >> 10),
            sum0=lambda w: rotr32(w, 2) ^ rotr32(w, 13) ^ rotr32(w, 22), sum1=lambda w: rotr32(w, 6) ^ rotr32(w, 11) ^ rotr32(w, 25))
s512 = dict(sig0=lambda w: rotr64(w, 1) ^ rotr64(w, 8) ^ (w >> 7), sig1=lambda w: rotr64(w, 19) ^ rotr64(w, 61) ^ (w >> 6),
            sum0=lambda w: rotr64(w, 28) ^ rotr64(w, 34) ^ rotr64(w, 39), sum1=lambda w: rotr64(w, 14) ^ rotr64(w, 18) ^ rotr64(w, 41))
ch = lambda e, f, g, m: (e & f) ^ ((~e & m) & g)
maj = lambda a, b, c: (a & b) ^ (a & c) ^ (b & c)
def compact(state, blocks, W, RK, s, m):
    n = len(RK)
    for block in blocks:
        msg = [int.from_bytes(block[W * i:W * i + W], "big") for i in range(16)]
        for i in range(16, n): msg.append((msg[i - 16] + s["sig0"](msg[i - 15]) + msg[i - 7] + s["sig1"](msg[i - 2])) & m)
        a, b, c, d, e, f, g, h = state
        for i in range(n):
            t1 = (s["sum1"](e) + ch(e, f, g, m) + RK[i] + msg[i] + h) & m
            t2 = (s["sum0"](a) + maj(a, b, c)) & m
            h, g, f, e, d, c, b, a = g, f, e, (d + t1) & m, c, b, a, (t1 + t2) & m
        state[:] = [(x + y) & m for x, y in zip(state, [a, b, c, d, e, f, g, h])]
def unroll(state, blocks, W, RK, s, m):
    n = len(RK)
    for block in blocks:
        st = list(state); msg = [0] * 16
        def rnd(R, w):
            a, b, c, d, e, f, g, h = st
            t1 = (s["sum1"](e) + RK[R] + ch(e, f, g, m) + w + h) & m
            t2 = (s["sum0"](a) + maj(a, b, c)) & m
            st[:] = [(t1 + t2) & m, a, b, c, (d + t1) & m, e, f, g]
        for R in range(16):
            w = int.from_bytes(block[W * R:W * R + W], "big"); msg[R] = w; rnd(R, w)
        for R in range(16, n):
            w = (msg[R % 16] + s["sig1"](msg[(R + 14) % 16]) + msg[(R + 9) % 16] + s["sig0"](msg[(R + 1) % 16])) & m
            msg[R % 16] = w; rnd(R, w)
        state[:] = [(x + y) & m for x, y in zip(state, st)]

# ---------- intrinsèques (un __m128i = entier de 128 bits ; un __m256i = (moitié basse, moitié haute)) ----------
l32 = lambda x: [(x >> (32 * i)) & M32 for i in range(4)]
f32 = lambda v: sum((y & M32) << (32 * i) for i, y in enumerate(v))
l64 = lambda x: [x & M64, x >> 64]
f64 = lambda v: (v[0] & M64) | ((v[1] & M64) << 64)
def _mm_set_epi32(e3, e2, e1, e0): return f32([e0, e1, e2, e3])
def _mm_setr_epi32(e0, e1, e2, e3): return f32([e0, e1, e2, e3])
def _mm_set_epi64x(e1, e0): return f64([e0, e1])
def _mm_add_epi32(a, b): return f32([x + y for x, y in zip(l32(a), l32(b))])
def _mm_add_epi64(a, b): return f64([x + y for x, y in zip(l64(a), l64(b))])
def _mm_xor_si128(a, b): return a ^ b
def _mm_srli_epi64(a, n): return f64([x >> n for x in l64(a)])
def _mm_slli_epi64(a, n): return f64([(x << n) & M64 for x in l64(a)])
def _mm_shuffle_epi32(a, imm): v = l32(a); return f32([v[(imm >> (2 * i)) & 3] for i in range(4)])
def _mm_alignr_epi8(a, b, imm): return (((a << 128) | b) >> (8 * imm)) & M128
def _mm_blend_epi16(a, b, imm): return sum(((b if (imm >> i) & 1 else a) >> (16 * i) & 0xFFFF) << (16 * i) for i in range(8))
def _mm_shuffle_epi8(a, mask):
    ab, mb = a.to_bytes(16, "little"), mask.to_bytes(16, "little")
    return int.from_bytes(bytes(0 if m & 0x80 else ab[m & 15] for m in mb), "little")
def _mm_loadu_si128(b): return int.from_bytes(b, "little")
def _mm_extract_epi64(a, i): return l64(a)[i]
Sg0 = s256["sum0"]; Sg1 = s256["sum1"]; sg0 = s256["sig0"]; sg1 = s256["sig1"]
def _mm_sha256rnds2_epu32(src1, src2, xmm0):   # SDM : SRC1 = (C, D, G, H), SRC2 = (A, B, E, F)
    a, b, e, f = (src2 >> 96) & M32, (src2 >> 64) & M32, (src2 >> 32) & M32, src2 & M32
    c, d, g, h = (src1 >> 96) & M32, (src1 >> 64) & M32, (src1 >> 32) & M32, src1 & M32
    for wk in (xmm0 & M32, (xmm0 >> 32) & M32):
        t = (ch(e, f, g, M32) + Sg1(e) + wk + h) & M32
        a, b, c, d, e, f, g, h = (t + maj(a, b, c) + Sg0(a)) & M32, a, b, c, (t + d) & M32, e, f, g
    return (a << 96) | (b << 64) | (e << 32) | f
def _mm_sha256msg1_epu32(src1, src2):
    w0, w1, w2, w3 = l32(src1); w4 = src2 & M32
    return f32([w0 + sg0(w1), w1 + sg0(w2), w2 + sg0(w3), w3 + sg0(w4)])
def _mm_sha256msg2_epu32(src1, src2):
    w14, w15 = (src2 >> 64) & M32, (src2 >> 96) & M32; v = l32(src1)
    w16 = (v[0] + sg1(w14)) & M32; w17 = (v[1] + sg1(w15)) & M32
    w18 = (v[2] + sg1(w16)) & M32; w19 = (v[3] + sg1(w17)) & M32
    return f32([w16, w17, w18, w19])
# AVX2 : par moitié de 128 bits
def _mm256_set_epi64x(e3, e2, e1, e0): return (f64([e0, e1]), f64([e2, e3]))
def _mm256_insertf128_si256(a, b, imm): return (b, a[1]) if imm == 0 else (a[0], b)
def _mm256_set_m128i(hi, lo): return (lo, hi)
def _mm256_extracti128_si256(a, imm): return a[imm]
def _mm256_shuffle_epi8(a, m): return (_mm_shuffle_epi8(a[0], m[0]), _mm_shuffle_epi8(a[1], m[1]))
def _mm256_add_epi64(a, b): return (_mm_add_epi64(a[0], b[0]), _mm_add_epi64(a[1], b[1]))
def _mm256_alignr_epi8(a, b, imm): return (_mm_alignr_epi8(a[0], b[0], imm), _mm_alignr_epi8(a[1], b[1], imm))
def _mm256_srli_epi64(a, n): return (_mm_srli_epi64(a[0], n), _mm_srli_epi64(a[1], n))
def _mm256_slli_epi64(a, n): return (_mm_slli_epi64(a[0], n), _mm_slli_epi64(a[1], n))
def _mm256_xor_si256(a, b): return (a[0] ^ b[0], a[1] ^ b[1])

# ---------- sha256/x86_sha.rs ----------
def rounds4(r, st, rest):
    rk = _mm_set_epi32(RK256[4 * r + 3], RK256[4 * r + 2], RK256[4 * r + 1], RK256[4 * r])
    t1 = _mm_add_epi32(rest, rk)
    st["cdgh"] = _mm_sha256rnds2_epu32(st["cdgh"], st["abef"], t1)
    t2 = _mm_shuffle_epi32(t1, 0x0E)
    st["abef"] = _mm_sha256rnds2_epu32(st["abef"], st["cdgh"], t2)
def schedule_rounds16(r, st, w):
    for i in range(4):
        w0, w1, w2, w3 = w[i], w[(i + 1) % 4], w[(i + 2) % 4], w[(i + 3) % 4]
        t1 = _mm_sha256msg1_epu32(w0, w1)
        t2 = _mm_alignr_epi8(w3, w2, 4)
        t3 = _mm_add_epi32(t1, t2)
        w[i] = _mm_sha256msg2_epu32(t3, w3)
        rounds4(r + i, st, w[i])
def x86_sha(state, blocks):
    dcba, hgfe = f32(state[0:4]), f32(state[4:8])
    cdab = _mm_shuffle_epi32(dcba, 0xB1); efgh = _mm_shuffle_epi32(hgfe, 0x1B)
    st = {"abef": _mm_alignr_epi8(cdab, efgh, 8), "cdgh": _mm_blend_epi16(efgh, cdab, 0xF0)}
    mask = _mm_set_epi64x(0x0C0D0E0F08090A0B, 0x0405060700010203)
    for block in blocks:
        abef_save, cdgh_save = st["abef"], st["cdgh"]
        w = [_mm_shuffle_epi8(_mm_loadu_si128(block[16 * i:16 * i + 16]), mask) for i in range(4)]
        for r in range(4): rounds4(r, st, w[r])
        for r in (4, 8, 12): schedule_rounds16(r, st, w)
        st["abef"] = _mm_add_epi32(st["abef"], abef_save); st["cdgh"] = _mm_add_epi32(st["cdgh"], cdgh_save)
    feba = _mm_shuffle_epi32(st["abef"], 0x1B); dchg = _mm_shuffle_epi32(st["cdgh"], 0xB1)
    dcba = _mm_blend_epi16(feba, dchg, 0xF0); hgef = _mm_alignr_epi8(dchg, feba, 8)
    state[:] = l32(dcba) + l32(hgef)

# ---------- sha512/x86_avx2.rs ----------
def rk(i): return f64([RK512[i], RK512[i + 1]])
def sha_round(s, x):
    t = (x + s[7] + s512["sum1"](s[4]) + (s[6] ^ (s[4] & (s[5] ^ s[6])))) & M64
    s[7] = (t + s512["sum0"](s[0]) + maj(s[0], s[1], s[2])) & M64
    s[3] = (s[3] + t) & M64
    s[:] = [s[7]] + s[:7]
def update_x(x, k64, ADD64, ALIGNR8, SRL64, SLL64, XOR):
    t0 = ALIGNR8(x[1], x[0], 8); t3 = ALIGNR8(x[5], x[4], 8); t2 = SRL64(t0, 1)
    x[0] = ADD64(x[0], t3); t3 = SRL64(t0, 7); t1 = SLL64(t0, 64 - 8); t0 = XOR(t3, t2)
    t2 = SRL64(t2, 8 - 1); t0 = XOR(t0, t1); t1 = SLL64(t1, 8 - 1); t0 = XOR(t0, t2); t0 = XOR(t0, t1)
    t3 = SRL64(x[7], 6); t2 = SLL64(x[7], 64 - 61); x[0] = ADD64(x[0], t0); t1 = SRL64(x[7], 19)
    t3 = XOR(t3, t2); t2 = SLL64(t2, 61 - 19); t3 = XOR(t3, t1); t1 = SRL64(t1, 61 - 19); t3 = XOR(t3, t2)
    t3 = XOR(t3, t1); x[0] = ADD64(x[0], t3)
    x[:] = x[1:] + [x[0]]
    return ADD64(x[7], k64)
AVX = (_mm_add_epi64, _mm_alignr_epi8, _mm_srli_epi64, _mm_slli_epi64, _mm_xor_si128)
AVX2 = (_mm256_add_epi64, _mm256_alignr_epi8, _mm256_srli_epi64, _mm256_slli_epi64, _mm256_xor_si256)
def extract_u64(a): return [_mm_extract_epi64(a, 0), _mm_extract_epi64(a, 1)]
def compress_avx(state, block):
    MASK = _mm_setr_epi32(0x04050607, 0x00010203, 0x0c0d0e0f, 0x08090a0b)
    x, ms = [0] * 8, [0] * 8; cur = list(state)
    for i in range(8):
        x[i] = _mm_shuffle_epi8(_mm_loadu_si128(block[16 * i:16 * i + 16]), MASK); ms[i] = _mm_add_epi64(x[i], rk(2 * i))
    for i in range(16, 80, 2):
        y = update_x(x, rk(i), *AVX); j = (i // 2) % 8
        for m in extract_u64(ms[j]): sha_round(cur, m)
        ms[j] = y
    for mm in ms:
        for m in extract_u64(mm): sha_round(cur, m)
    state[:] = [(a + b) & M64 for a, b in zip(state, cur)]
def x86_avx2(state, blocks):
    head_n = len(blocks) % 2
    if head_n: compress_avx(state, blocks[0])
    for k in range(head_n, len(blocks), 2):
        pair = blocks[k] + blocks[k + 1]
        MASK = _mm256_set_epi64x(0x08090A0B0C0D0E0F, 0x0001020304050607, 0x08090A0B0C0D0E0F, 0x0001020304050607)
        x = [(0, 0)] * 8; ms = [0] * 8; t2 = [0] * 40
        for i in range(8):
            d0 = _mm_loadu_si128(pair[16 * i:16 * i + 16]); d1 = _mm_loadu_si128(pair[16 * (8 + i):16 * (8 + i) + 16])
            x[i] = _mm256_insertf128_si256(x[i], d1, 1); x[i] = _mm256_insertf128_si256(x[i], d0, 0)
            x[i] = _mm256_shuffle_epi8(x[i], MASK)
            t = rk(2 * i); y = _mm256_add_epi64(x[i], _mm256_set_m128i(t, t))
            ms[i] = _mm256_extracti128_si256(y, 0); t2[i] = _mm256_extracti128_si256(y, 1)
        cur = list(state)
        for i in range(16, 80, 2):
            t = rk(i); y = update_x(x, _mm256_set_m128i(t, t), *AVX2); j = (i // 2) % 8
            for m in extract_u64(ms[j]): sha_round(cur, m)
            ms[j] = _mm256_extracti128_si256(y, 0); t2[i // 2] = _mm256_extracti128_si256(y, 1)
        for mm in ms:
            for m in extract_u64(mm): sha_round(cur, m)
        state[:] = [(a + b) & M64 for a, b in zip(state, cur)]
        cur = list(state)
        for mm in t2:
            for m in extract_u64(mm): sha_round(cur, m)
        state[:] = [(a + b) & M64 for a, b in zip(state, cur)]

# ---------- empreinte complète (remplissage de la FIPS 180-4) ----------
def hacher(msg, bs, W, iv, comp, outlen):
    L = len(msg) * 8
    pad = msg + b"\x80" + bytes((-(len(msg) + 1 + 2 * W)) % bs) + L.to_bytes(2 * W, "big")
    blocks = [pad[i:i + bs] for i in range(0, len(pad), bs)]
    state = list(iv); comp(state, blocks)
    return b"".join(v.to_bytes(W, "big") for v in state)[:outlen]
c256 = lambda f: (lambda st, bl: f(st, bl, 4, RK256, s256, M32))
c512 = lambda f: (lambda st, bl: f(st, bl, 8, RK512, s512, M64))
MOTEURS256 = {"compact": c256(compact), "unroll": c256(unroll), "x86_sha": x86_sha}
MOTEURS512 = {"compact": c512(compact), "unroll": c512(unroll), "x86_avx2": x86_avx2}
# SHA-512/t : fonction de génération des vecteurs initiaux (FIPS 180-4, § 5.3.6)
def iv_512t(t):
    base = [h ^ 0xa5a5a5a5a5a5a5a5 for h in H["H512_512"]]
    return [int.from_bytes(hacher(f"SHA-512/{t}".encode(), 128, 8, base, MOTEURS512["compact"], 64)[8 * i:8 * i + 8], "big") for i in range(8)]
if H["H512_224"] != iv_512t(224): ecart("H512_224")
if H["H512_256"] != iv_512t(256): ecart("H512_256")
VARIANTES = [("sha224", 64, 4, "H256_224", MOTEURS256, 28), ("sha256", 64, 4, "H256_256", MOTEURS256, 32),
             ("sha384", 128, 8, "H512_384", MOTEURS512, 48), ("sha512", 128, 8, "H512_512", MOTEURS512, 64),
             ("sha512_224", 128, 8, "H512_224", MOTEURS512, 28), ("sha512_256", 128, 8, "H512_256", MOTEURS512, 32)]
rng = random.Random(23122026)
N = int(sys.argv[2]) if len(sys.argv) > 2 else 800
longueurs = sorted({0, 1, 55, 56, 63, 64, 65, 111, 112, 127, 128, 129, 255, 256, 257, 384, 512})
for n in range(N):
    L = longueurs[n] if n < len(longueurs) else rng.choice([rng.randrange(0, 300), rng.randrange(0, 2000)])
    msg = rng.randbytes(L)
    for nom, bs, W, iv, moteurs, out in VARIANTES:
        attendu = hashlib.new(nom, msg).digest()
        for mot, f in moteurs.items():
            if hacher(msg, bs, W, H[iv], f, out) != attendu: ecart(f"{nom}, moteur {mot}, {L} octets")
    if ecarts > 5: break
print(f"sha2 (x86 et logiciel) : constantes et vecteurs initiaux recalculés (FIPS 180-4) ; {N} messages, six variantes, "
      f"moteurs compact, unroll, SHA-NI et AVX2 (chemins à un et à deux blocs) contre hashlib ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
