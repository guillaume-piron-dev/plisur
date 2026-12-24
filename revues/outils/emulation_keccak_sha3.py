"""Lancer : python -I -X utf8 -B revues/outils/emulation_keccak_sha3.py <consts.rs> [tirages, 3 000 par défaut]
(<consts.rs> : src/consts.rs de keccak 0.2.2, à prendre dans le registre de Cargo).
keccak 0.2.2 (moteur logiciel, src/backends/soft.rs : keccak_p pour des voies de 8, 16, 32 et 64 bits ; moteur
aarch64, src/backends/aarch64_sha3.rs, d'après la lecture des intrinsèques de l'ACLE d'Arm écrite plus bas), sponge-cursor
0.1.0 (absorption et extraction, src/lib.rs et src/u64_le_utils.rs), sha3 0.12.0 (remplissage et sortie fixe,
src/utils.rs) et shake 0.1.0 (remplissage et lecteur) refaits pas à pas en Python. Les constantes RC, RHO et PI sont
lues dans consts.rs et recalculées d'après la FIPS 202 ; la permutation est comparée à une référence écrite à part
d'après les § 3.2 et 3.3 de la FIPS 202 (coordonnées x, y, z), pour chaque largeur et chaque nombre de tours ; SHA3 et
SHAKE sont comparés à hashlib, sur des messages coupés en morceaux au hasard et lus par morceaux au hasard, dont les
longueurs autour du débit ; Keccak-256 est ancré sur l'empreinte connue du message vide."""
import hashlib, random, re, sys
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)

# ---------- constantes de la crate, lues et recalculées ----------
texte = open(sys.argv[1], encoding="utf-8").read()
def tableau(nom): return [int(x, 0) for x in re.findall(r"0x[0-9a-fA-F]+|\d+", re.search(nom + r"[^=]*=\s*\[([^\]]*)\]", texte).group(1))]
RHO, PI, RC = tableau("RHO"), tableau("PI"), tableau("RC")
TOURS = {8: 18, 16: 20, 32: 22, 64: 24}
for w, n in TOURS.items():
    if int(re.search(rf"F{25 * w}_ROUNDS: usize = (\d+)", texte).group(1)) != n: ecart(f"F{25 * w}_ROUNDS")
def rc_bit(t):  # FIPS 202, algorithme 5
    if t % 255 == 0: return 1
    r = [1, 0, 0, 0, 0, 0, 0, 0]
    for _ in range(t % 255):
        r = [0] + r
        r[0] ^= r[8]; r[4] ^= r[8]; r[5] ^= r[8]; r[6] ^= r[8]
        r = r[:8]
    return r[0]
def rc_ref(ir, l):  # FIPS 202, algorithme 6
    return sum(rc_bit(j + 7 * ir) << (2**j - 1) for j in range(l + 1))
if RC != [rc_ref(i, 6) for i in range(24)]: ecart("RC")
x, y, rho, pi = 1, 0, [], []
for t in range(24):
    rho.append((t + 1) * (t + 2) // 2 % 64)
    x, y = y, (2 * x + 3 * y) % 5
    pi.append(x + 5 * y)
if RHO != rho: ecart("RHO")
if PI != pi: ecart("PI")

# ---------- référence : FIPS 202 § 3.2 et 3.3, en coordonnées ----------
def ref_p(lanes, w, nr):
    l = w.bit_length() - 1; m = (1 << w) - 1
    A = [[lanes[x + 5 * y] for y in range(5)] for x in range(5)]
    rot = lambda v, n: ((v << (n % w)) | (v >> ((w - n % w) % w))) & m
    for ir in range(12 + 2 * l - nr, 12 + 2 * l):
        C = [A[x][0] ^ A[x][1] ^ A[x][2] ^ A[x][3] ^ A[x][4] for x in range(5)]
        D = [C[(x - 1) % 5] ^ rot(C[(x + 1) % 5], 1) for x in range(5)]
        A = [[A[x][y] ^ D[x] for y in range(5)] for x in range(5)]
        B = [[0] * 5 for _ in range(5)]; B[0][0] = A[0][0]; x, y = 1, 0
        for t in range(24):  # ρ, algorithme 2
            B[x][y] = rot(A[x][y], (t + 1) * (t + 2) // 2); x, y = y, (2 * x + 3 * y) % 5
        A = [[B[(x + 3 * y) % 5][x] for y in range(5)] for x in range(5)]  # π
        A = [[A[x][y] ^ ((~A[(x + 1) % 5][y] & m) & A[(x + 2) % 5][y]) for y in range(5)] for x in range(5)]  # χ
        A[0][0] ^= rc_ref(ir, l)  # ι
    return [A[i % 5][i // 5] for i in range(25)]

# ---------- la crate : keccak_p du moteur logiciel ----------
def keccak_p(state, w, rounds):
    m = (1 << w) - 1; rot = lambda v, n: ((v << (n % w)) | (v >> ((w - n % w) % w))) & m
    rcs = [c & m for c in RC[:TOURS[w]]][TOURS[w] - rounds:]   # L::RC tronqué, puis last_chunk::<ROUNDS>
    for rc in rcs:
        array = [0] * 5
        for x in range(5):
            for y in range(5): array[x] ^= state[5 * y + x]
        for x in range(5):
            t1 = array[(x + 4) % 5]; t2 = rot(array[(x + 1) % 5], 1)
            for y in range(5): state[5 * y + x] ^= t1 ^ t2
        last = state[1]
        for x in range(24):
            array[0] = state[PI[x]]; state[PI[x]] = rot(last, RHO[x]); last = array[0]
        for ys in range(5):
            y = 5 * ys; array = state[y:y + 5]
            for x in range(5): state[y + x] = array[x] ^ ((~array[(x + 1) % 5] & m) & array[(x + 2) % 5])
        state[0] ^= rc
f1600 = lambda s: keccak_p(s, 64, 24)
rng = random.Random(23122026)
for w, nmax in TOURS.items():
    for nr in sorted({1, 12, nmax // 2, nmax}):
        for _ in range(20):
            s = [rng.getrandbits(w) for _ in range(25)]; e = list(s); keccak_p(e, w, nr)
            if e != ref_p(s, w, nr): ecart(f"keccak_p voies de {w} bits, {nr} tours"); break
# moteur aarch64 (src/backends/aarch64_sha3.rs), voie par voie, avec la lecture des intrinsèques de l'ACLE d'Arm :
# veor3q(a, b, c) = a ^ b ^ c ; vrax1q(a, b) = a ^ rotl(b, 1) ; vxarq::<k>(a, b) = rotr(a ^ b, k) ; vbcaxq(a, b, c) = a ^ (b & ~c)
M64 = (1 << 64) - 1
rotl64 = lambda v, n: ((v << n) | (v >> (64 - n))) & M64 if n % 64 else v
eor3 = lambda a, b, c: a ^ b ^ c
rax1 = lambda a, b: a ^ rotl64(b, 1)
xar = lambda k, a, b: rotl64(a ^ b, 64 - k)
bcax = lambda a, b, c: a ^ (b & ~c & M64)
def arm_p1600(state, round_count):
    assert round_count <= 24
    s = list(state)
    for rc in RC[24 - round_count:]:
        c = [eor3(s[i], s[5 + i], eor3(s[10 + i], s[15 + i], s[20 + i])) for i in range(5)]
        d0, d1, d2, d3, d4 = rax1(c[4], c[1]), rax1(c[0], c[2]), rax1(c[1], c[3]), rax1(c[2], c[4]), rax1(c[3], c[0])
        v = {0: s[0] ^ d0, 25: xar(63, s[1], d1), 1: xar(20, s[6], d1), 6: xar(44, s[9], d4), 9: xar(3, s[22], d2),
             22: xar(25, s[14], d4), 14: xar(46, s[20], d0), 26: xar(2, s[2], d2), 2: xar(21, s[12], d2),
             12: xar(39, s[13], d3), 13: xar(56, s[19], d4), 19: xar(8, s[23], d3), 23: xar(23, s[15], d0),
             15: xar(37, s[4], d4), 28: xar(50, s[24], d4), 24: xar(62, s[21], d1), 8: xar(9, s[8], d3),
             4: xar(19, s[16], d1), 16: xar(28, s[5], d0), 5: xar(36, s[3], d3), 27: xar(43, s[18], d3),
             3: xar(49, s[17], d2), 30: xar(54, s[11], d1), 31: xar(58, s[7], d2), 29: xar(61, s[10], d0)}
        t = [v[k] for k in (0, 25, 26, 5, 15, 16, 1, 31, 8, 6, 29, 30, 2, 12, 22, 23, 4, 3, 27, 13, 14, 24, 9, 19, 28)]
        B = lambda a, b, c: bcax(t[a], t[b], t[c])
        s = [B(0, 12, 6) ^ rc, B(6, 18, 12), B(12, 24, 18), B(18, 0, 24), B(24, 6, 0),
             B(3, 10, 9), B(9, 16, 10), B(10, 22, 16), B(16, 3, 22), B(22, 9, 3),
             B(1, 13, 7), B(7, 19, 13), B(13, 20, 19), B(19, 1, 20), B(20, 7, 1),
             B(4, 11, 5), B(5, 17, 11), B(11, 23, 17), B(17, 4, 23), B(23, 5, 4),
             B(2, 14, 8), B(8, 15, 14), B(14, 21, 15), B(15, 2, 21), B(21, 8, 2)]
    return s
for nr in (1, 12, 24):
    for _ in range(50):
        s0 = [rng.getrandbits(64) for _ in range(25)]
        if arm_p1600(s0, nr) != ref_p(s0, 64, nr): ecart(f"moteur aarch64, {nr} tours"); break
if ref_p([0] * 25, 64, 24)[0] != 0xF1258F7940E1DDE7: ecart("Keccak-f[1600] de l'état nul, première voie")

# ---------- la crate : sponge-cursor, sha3 et shake ----------
lane_bytes = lambda st: b"".join(v.to_bytes(8, "little") for v in st)
class Cursor:
    def __init__(self, rate): self.rate, self.pos = rate, 0
    def set_pos(self, p):
        assert p < self.rate, "set_pos"
        self.pos = p
    def absorb_partial(self, st, off, data):
        assert off + len(data) <= self.rate
        for i, b in enumerate(data): st[(off + i) // 8] ^= b << (8 * ((off + i) % 8))
    def absorb(self, st, data):
        if self.pos:
            rem = self.rate - self.pos
            if len(data) < rem:
                self.absorb_partial(st, self.pos, data); self.set_pos(self.pos + len(data)); return
            self.absorb_partial(st, self.pos, data[:rem]); data = data[rem:]; f1600(st)
        n = len(data) // self.rate * self.rate
        for i in range(0, n, self.rate):
            for k in range(self.rate // 8): st[k] ^= int.from_bytes(data[i + 8 * k:i + 8 * k + 8], "little")
            f1600(st)
        tail = data[n:]
        if tail: self.absorb_partial(st, 0, tail)
        self.set_pos(len(tail))
    def squeeze(self, st, k):
        out = b""
        if self.pos:
            rem = self.rate - self.pos
            if k < rem:
                out = lane_bytes(st)[self.pos:self.pos + k]; self.set_pos(self.pos + k); return out
            out = lane_bytes(st)[self.pos:self.rate]; k -= rem
        for _ in range(k // self.rate): f1600(st); out += lane_bytes(st)[:self.rate]
        t = k % self.rate
        if t: f1600(st); out += lane_bytes(st)[:t]
        self.set_pos(t); return out
def pad(st, cur, p):
    st[cur.pos // 8] ^= p << (8 * (cur.pos % 8)); st[cur.rate // 8 - 1] ^= 1 << 63
def morceaux(msg):
    i = 0
    while i < len(msg):
        n = rng.choice([0, 1, 7, 8, 9, rng.randrange(1, 400)]); yield msg[i:i + n]; i += n
def sha3_crate(msg, rate, outlen, p=0x06):
    st, cur = [0] * 25, Cursor(rate)
    for m in morceaux(msg): cur.absorb(st, m)
    pad(st, cur, p); f1600(st); return lane_bytes(st)[:outlen]
def shake_crate(msg, rate, lectures):
    st, cur = [0] * 25, Cursor(rate)
    for m in morceaux(msg): cur.absorb(st, m)
    pad(st, cur, 0x1F); rd = Cursor(rate)  # le lecteur part de pos = 0 et permute avant de lire
    return b"".join(rd.squeeze(st, k) for k in lectures)
SHA3 = [("sha3_224", 144, 28), ("sha3_256", 136, 32), ("sha3_384", 104, 48), ("sha3_512", 72, 64)]
SHAKE = [("shake_128", 168), ("shake_256", 136)]
if sha3_crate(b"", 136, 32, 0x01).hex() != "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470": ecart("Keccak-256 du message vide")
N = int(sys.argv[2]) if len(sys.argv) > 2 else 3000
longueurs = sorted({0, 1, 7, 8, 9} | {r + d for r in (72, 104, 136, 144, 168) for d in (-1, 0, 1)} | {2 * 168, 2 * 168 + 1})
for n in range(N):
    L = longueurs[n] if n < len(longueurs) else rng.choice([rng.randrange(0, 600), rng.randrange(0, 5000)])
    msg = rng.randbytes(L)
    for nom, rate, out in SHA3:
        if sha3_crate(msg, rate, out) != hashlib.new(nom, msg).digest(): ecart(f"{nom}, {L} octets")
    for nom, rate in SHAKE:
        lectures = [rng.choice([0, 1, rate - 1, rate, rate + 1, rng.randrange(1, 3 * rate)]) for _ in range(rng.randrange(1, 6))]
        if shake_crate(msg, rate, lectures) != hashlib.new(nom, msg).digest(sum(lectures)): ecart(f"{nom}, {L} octets, lectures {lectures}")
print(f"keccak, sponge-cursor, sha3, shake : constantes vérifiées ; permutation comparée à la FIPS 202 pour 4 largeurs et pour le moteur aarch64 ; "
      f"{N} messages (SHA3-224 à 512, SHAKE128 et 256, coupes et lectures au hasard) ; Keccak-256 ancré ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
