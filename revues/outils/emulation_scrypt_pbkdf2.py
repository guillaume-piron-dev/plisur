"""Lancer : python -I -X utf8 -B revues/outils/emulation_scrypt_pbkdf2.py [tirages, 300 par défaut]
scrypt 0.12.0 (src/lib.rs, romix.rs, block_mix/soft.rs, block_mix/sse2.rs, block_mix/pivot.rs), salsa20 0.11.0
(SalsaCore et le moteur logiciel : Salsa20/8 de scrypt) et pbkdf2 0.13.0 (pbkdf2_body, pbkdf2) refaits en Python ;
le mélange SSE2 est refait voie par voie (_mm_add_epi32, rotations par décalages, _mm_shuffle_epi32), avec
shuffle_in et shuffle_out. Comparés à hashlib.pbkdf2_hmac (SHA-256 et SHA-512) et à hashlib.scrypt, pour les deux
mélanges, sur des paramètres tirés au hasard. Le contrôle de Params::new est refait aussi, avec la multiplication r * p
sur 32 bits telle qu'elle est écrite."""
import hashlib, hmac, random, sys
M32 = 2**32 - 1
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)
rotl = lambda x, n: ((x << n) | (x >> (32 - n))) & M32
# ---------- pbkdf2 0.13.0 ----------
def pbkdf2_hmac(nom, password, salt, rounds, dklen):
    n = hashlib.new(nom).digest_size; res = bytearray(dklen)
    for i in range(0, dklen, n):
        idx = i // n
        if idx > M32: raise OverflowError("i as u32")
        if idx + 1 > M32: raise OverflowError("(i + 1) déborde : overflow-checks")
        u = hmac.new(password, salt + (idx + 1).to_bytes(4, "big"), nom).digest(); ch = bytearray(u)
        for _ in range(1, rounds):
            u = hmac.new(password, u, nom).digest(); ch = bytearray(a ^ b for a, b in zip(ch, u))
        res[i:i + n] = ch[:min(n, dklen - i)]
    return bytes(res)
# ---------- salsa20 0.11.0 : SalsaCore<U4> + moteur logiciel ----------
def quarter_round(a, b, c, d, s):
    s[b] ^= rotl((s[a] + s[d]) & M32, 7); s[c] ^= rotl((s[b] + s[a]) & M32, 9)
    s[d] ^= rotl((s[c] + s[b]) & M32, 13); s[a] ^= rotl((s[d] + s[c]) & M32, 18)
def run_rounds(state, R):
    res = list(state)
    for _ in range(R):
        for q in ((0, 4, 8, 12), (5, 9, 13, 1), (10, 14, 2, 6), (15, 3, 7, 11), (0, 1, 2, 3), (5, 6, 7, 4), (10, 11, 8, 9), (15, 12, 13, 14)):
            quarter_round(*q, res)
    return [(x + y) & M32 for x, y in zip(res, state)]
def salsa8_block(t):  # SalsaCore::<U4>::from_raw_state(t2).write_keystream_block
    st = [int.from_bytes(t[4 * i:4 * i + 4], "little") for i in range(16)]
    return b"".join(x.to_bytes(4, "little") for x in run_rounds(st, 4))
def block_mix_soft(inp):
    out = bytearray(len(inp)); x = inp[-64:]
    for i in range(len(inp) // 64):
        t = bytes(a ^ b for a, b in zip(x, inp[64 * i:64 * i + 64])); x = salsa8_block(t)
        pos = (i // 2) * 64 if i % 2 == 0 else (i // 2) * 64 + len(inp) // 2
        out[pos:pos + 64] = x
    return bytes(out)
# ---------- scrypt 0.12.0 : SSE2 voie par voie ----------
PIVOT = [0, 5, 10, 15, 4, 9, 14, 3, 8, 13, 2, 7, 12, 1, 6, 11]
INV = [PIVOT.index(i) for i in range(16)]
def shuffle(b, perm):
    out = bytearray(b)
    for k in range(0, len(b), 64):
        t = [b[k + 4 * j:k + 4 * j + 4] for j in range(16)]
        out[k:k + 64] = b"".join(t[perm[i]] for i in range(16))
    return bytes(out)
v = lambda b: [int.from_bytes(b[4 * i:4 * i + 4], "little") for i in range(4)]
add = lambda a, b: [(x + y) & M32 for x, y in zip(a, b)]
xor = lambda a, b: [x ^ y for x, y in zip(a, b)]
rol = lambda w, n: [((x << n) & M32) | (x >> (32 - n)) for x in w]      # _mm_or_si128(_mm_slli_epi32, _mm_srli_epi32)
shuf = lambda a, imm: [a[(imm >> (2 * i)) & 3] for i in range(4)]       # _mm_shuffle_epi32
def block_mix_sse2(inp):
    out = bytearray(len(inp)); last = inp[-64:]
    a, b, c, d = v(last[0:16]), v(last[16:32]), v(last[32:48]), v(last[48:64])
    for i in range(len(inp) // 64):
        ch = inp[64 * i:64 * i + 64]
        pos = (i // 2) * 64 if i % 2 == 0 else (i // 2) * 64 + len(inp) // 2
        a, b, c, d = xor(a, v(ch[0:16])), xor(b, v(ch[16:32])), xor(c, v(ch[32:48])), xor(d, v(ch[48:64]))
        saves = (a, b, c, d)
        for _ in range(8):
            b = xor(b, rol(add(a, d), 7)); c = xor(c, rol(add(b, a), 9))
            d = xor(d, rol(add(c, b), 13)); a = xor(a, rol(add(d, c), 18))
            d = shuf(d, 0b00_11_10_01); c = shuf(c, 0b01_00_11_10); b = shuf(b, 0b10_01_00_11)
            b, d = d, b
        a, b, c, d = add(a, saves[0]), add(b, saves[1]), add(c, saves[2]), add(d, saves[3])
        out[pos:pos + 64] = b"".join(x.to_bytes(4, "little") for x in a + b + c + d)
    return bytes(out)
def ro_mix(b, n, mix, sse):
    ln = len(b)
    if sse: b = shuffle(b, PIVOT)
    V = []
    for _ in range(n):
        V.append(b); b = mix(b)
    for _ in range(n):
        j = int.from_bytes(b[ln - 64:ln - 60], "little") & (n - 1)
        t = bytes(x ^ y for x, y in zip(b, V[j])); b = mix(t)
    return shuffle(b, INV) if sse else b
def params_new(log_n, r, p):  # Params::new, avec r * p sur 32 bits comme écrit
    if not (r > 0 and p > 0 and log_n < 64): return None
    if r * 128 * (1 << log_n) >= 2**64 or r * 128 * p >= 2**64: return None
    if (r * p) & M32 >= 0x4000_0000: return None
    return (log_n, r, p)
def scrypt(password, salt, log_n, r, p, dklen, sse):
    b = pbkdf2_hmac("sha256", password, salt, 1, p * r * 128)
    b = b"".join(ro_mix(b[k:k + 128 * r], 1 << log_n, block_mix_sse2 if sse else block_mix_soft, sse) for k in range(0, len(b), 128 * r))
    return pbkdf2_hmac("sha256", password, b, 1, dklen)
rng = random.Random(23122026)
N = int(sys.argv[1]) if len(sys.argv) > 1 else 300
for n in range(N):
    pw, salt = rng.randbytes(rng.randrange(0, 80)), rng.randbytes(rng.randrange(0, 40))
    nom = rng.choice(["sha256", "sha512"]); rounds = rng.randrange(1, 40); dk = rng.randrange(1, 300)
    if pbkdf2_hmac(nom, pw, salt, rounds, dk) != hashlib.pbkdf2_hmac(nom, pw, salt, rounds, dk): ecart(f"pbkdf2 {nom}")
    if n % 3 == 0:
        log_n, r, p, dk = rng.randrange(1, 8), rng.randrange(1, 4), rng.randrange(1, 3), rng.randrange(1, 80)
        attendu = hashlib.scrypt(pw, salt=salt, n=1 << log_n, r=r, p=p, maxmem=64 * 1024 * 1024, dklen=dk)
        for sse in (False, True):
            if scrypt(pw, salt, log_n, r, p, dk, sse) != attendu: ecart(f"scrypt ({'sse2' if sse else 'logiciel'}) N=2^{log_n} r={r} p={p}")
    if ecarts > 5: break
# Params::new : le débordement de r * p sur 32 bits laisse passer r * p >= 2^30
accepte = params_new(10, 65536, 65536)
print(f"scrypt, salsa20, pbkdf2 : {N} tirages pbkdf2 (SHA-256, SHA-512) et {N // 3 + 1} scrypt (mélanges logiciel et SSE2) "
      f"contre hashlib ; écarts : {ecarts} ; Params::new(10, 65536, 65536) sans contrôle de débordement : "
      f"{'accepté (r * p = 2^32 replié à 0)' if accepte else 'refusé'}")
sys.exit(1 if ecarts else 0)
