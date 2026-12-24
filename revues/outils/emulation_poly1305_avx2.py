"""Lancer : python -I -X utf8 -B revues/outils/emulation_poly1305_avx2.py [tirages, 20 000 par défaut] [dossier src/fuzz de la crate]
poly1305 0.9.1, moteur AVX2 (src/backend/avx2.rs et src/backend/avx2/helpers.rs, d'après Goll et Gueron) refait
voie par voie : chaque intrinsèque employée est écrite ici d'après le guide des intrinsèques d'Intel (voies de 32 et
de 64 bits, la voie 0 en bas), et chaque fonction de helpers.rs est recopiée expression par expression. Les moitiés
hautes que _mm256_castsi128_si256 laisse indéfinies sont remplies au hasard ; chaque débordement d'une addition de
voie est compté (ils doivent être nuls, hors des soustractions voulues). L'automate de avx2.rs (blocs en cache, bloc
partiel, chemin rapide par quatre blocs, finalisation) est refait aussi ; les étiquettes sont comparées à une
référence de la RFC 8439 écrite à part et ancrée sur son vecteur de la § 2.5.2. La réduction finale est aussi essayée
seule, sur des accumulateurs proches de p et au-delà, que des messages tirés au hasard n'atteignent presque jamais ; et
les entrées qui ont fait tomber d'anciennes versions (dossier src/fuzz de la crate, s'il est donné) sont rejouées."""
import random, sys
M32, M64 = 2**32 - 1, 2**64 - 1
P = 2**130 - 5
ecarts, debordements = 0, 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)
rng = random.Random(23122026)

# ---------- intrinsèques (un __m256i = 8 voies de 32 bits, voie 0 en bas ; un __m128i = 4 voies) ----------
def q(v): return [v[2 * i] | (v[2 * i + 1] << 32) for i in range(4)]          # 4 voies de 64 bits
def d(w): return [x for u in w for x in (u & M32, u >> 32)]                     # retour en 8 voies de 32 bits
def _mm256_set_epi32(*e): return [x & M32 for x in reversed(e)]
def _mm256_set_epi64x(*e): return d([x & M64 for x in reversed(e)])
def _mm256_set1_epi32(x): return [x & M32] * 8
def _mm256_set1_epi64x(x): return d([x & M64] * 4)
def _mm256_permutevar8x32_epi32(a, i): return [a[i[k] & 7] for k in range(8)]
def _mm256_permute4x64_epi64(a, imm): w = q(a); return d([w[(imm >> (2 * k)) & 3] for k in range(4)])
def _mm256_mul_epu32(a, b): return d([a[2 * k] * b[2 * k] for k in range(4)])
def compte(r, m):
    global debordements
    debordements += sum(1 for x in r if x > m)
    return [x & m for x in r]
def _mm256_add_epi64(a, b): return d(compte([x + y for x, y in zip(q(a), q(b))], M64))
def _mm256_add_epi32(a, b): return compte([x + y for x, y in zip(a, b)], M32)
def _mm256_sub_epi32(a, b): return [(x - y) & M32 for x, y in zip(a, b)]       # retenue voulue
def _mm256_and_si256(a, b): return [x & y for x, y in zip(a, b)]
def _mm256_or_si256(a, b): return [x | y for x, y in zip(a, b)]
def _mm256_xor_si256(a, b): return [x ^ y for x, y in zip(a, b)]
def _mm256_blend_epi32(a, b, imm): return [b[k] if (imm >> k) & 1 else a[k] for k in range(8)]
def _mm256_srli_epi64(a, n): return d([x >> n if n < 64 else 0 for x in q(a)])
def _mm256_slli_epi64(a, n): return d([(x << n) & M64 if n < 64 else 0 for x in q(a)])
def _mm256_srli_epi32(a, n): return [x >> n if n < 32 else 0 for x in a]
def _mm256_slli_epi32(a, n): return [(x << n) & M32 if n < 32 else 0 for x in a]
def _mm256_srlv_epi64(a, c): return d([x >> n if n < 64 else 0 for x, n in zip(q(a), q(c))])
def _mm256_srlv_epi32(a, c): return [x >> n if n < 32 else 0 for x, n in zip(a, c)]
def _mm256_sllv_epi32(a, c): return [(x << n) & M32 if n < 32 else 0 for x, n in zip(a, c)]
def _mm256_unpacklo_epi64(a, b): x, y = q(a), q(b); return d([x[0], y[0], x[2], y[2]])
def _mm256_unpackhi_epi64(a, b): x, y = q(a), q(b); return d([x[1], y[1], x[3], y[3]])
def _mm256_unpacklo_epi32(a, b): return [a[0], b[0], a[1], b[1], a[4], b[4], a[5], b[5]]
def _mm256_unpackhi_epi32(a, b): return [a[2], b[2], a[3], b[3], a[6], b[6], a[7], b[7]]
def _mm256_castsi256_si128(a): return a[:4]
def _mm256_castsi128_si256(a): return list(a) + [rng.getrandbits(32) for _ in range(4)]   # moitié haute indéfinie
def _mm256_broadcastd_epi32(a): return [a[0]] * 8
def _mm256_permute2x128_si256(a, b, imm):
    h = [a[:4], a[4:], b[:4], b[4:]]
    pick = lambda c: [0] * 4 if c & 8 else h[c & 3]
    return pick(imm & 15) + pick((imm >> 4) & 15)
def _mm256_inserti128_si256(a, b, imm): return (list(b) + a[4:]) if imm == 0 else (a[:4] + list(b))
def _mm256_extractf128_si256(a, imm): return a[4:] if imm else a[:4]
def _mm_loadu_si128(b): return [int.from_bytes(b[4 * k:4 * k + 4], "little") for k in range(4)]
def _mm256_loadu_si256(b): return [int.from_bytes(b[4 * k:4 * k + 4], "little") for k in range(8)]
def _mm_storeu_si128(v): return b"".join(x.to_bytes(4, "little") for x in v)
def set02(x3, x2, x1, x0): return (x3 << 6) | (x2 << 4) | (x1 << 2) | x0

# ---------- helpers.rs, recopié ----------
class Aligned130:
    def __init__(s, v): s.v = v
    @staticmethod
    def new(x):
        xl = _mm256_sllv_epi32(x, _mm256_set_epi32(32, 32, 32, 24, 18, 12, 6, 0))
        xh = _mm256_permutevar8x32_epi32(
            _mm256_srlv_epi32(x, _mm256_set_epi32(32, 32, 32, 2, 8, 14, 20, 26)),
            _mm256_set_epi32(6, 5, 4, 3, 2, 1, 0, 7))
        return Aligned130(_mm256_and_si256(_mm256_or_si256(xl, xh),
            _mm256_set_epi32(0, 0, 0, 0x3ffffff, 0x3ffffff, 0x3ffffff, 0x3ffffff, 0x3ffffff)))
    @staticmethod
    def from_block(block):
        return Aligned130.new(_mm256_or_si256(
            _mm256_and_si256(_mm256_castsi128_si256(_mm_loadu_si128(block)), _mm256_set_epi64x(0, 0, -1, -1)),
            _mm256_set_epi64x(0, 1, 0, 0)))
    @staticmethod
    def from_partial_block(block):
        return Aligned130.new(_mm256_and_si256(_mm256_castsi128_si256(_mm_loadu_si128(block)), _mm256_set_epi64x(0, 0, -1, -1)))
    def __add__(s, o): return Aligned130(_mm256_add_epi32(s.v, o.v))
    def __mul__(s, other):  # Mul<PrecomputedMultiplier> for Aligned130
        x, y, z = s.v, other.a, other.a_5
        v0 = _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x, _mm256_set_epi64x(4, 3, 2, 1)),
                              _mm256_permutevar8x32_epi32(y, _mm256_set_epi64x(7, 7, 7, 7)))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x, _mm256_set_epi64x(3, 2, 1, 0)),
                                                   _mm256_broadcastd_epi32(_mm256_castsi256_si128(y))))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x, _mm256_set_epi64x(1, 1, 3, 3)),
                                                   _mm256_permutevar8x32_epi32(y, _mm256_set_epi64x(2, 1, 6, 5))))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(_mm256_permute4x64_epi64(x, set02(1, 0, 0, 2)),
                                                   _mm256_blend_epi32(_mm256_permutevar8x32_epi32(y, _mm256_set_epi64x(1, 2, 1, 1)), z, 0x03)))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(_mm256_permute4x64_epi64(x, set02(0, 2, 2, 1)),
                                                   _mm256_permutevar8x32_epi32(y, _mm256_set_epi64x(3, 6, 5, 6))))
        v1 = _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x, _mm256_set_epi64x(3, 2, 1, 0)),
                              _mm256_permutevar8x32_epi32(y, _mm256_set_epi64x(1, 2, 3, 4)))
        v1 = _mm256_add_epi64(v1, _mm256_permute4x64_epi64(v1, set02(1, 0, 3, 2)))
        v1 = _mm256_add_epi64(v1, _mm256_permute4x64_epi64(v1, set02(0, 0, 0, 1)))
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(_mm256_permute4x64_epi64(x, set02(0, 0, 0, 2)), y))
        return Unreduced130(v0, v1)
class PrecomputedMultiplier:
    def __init__(s, a, a_5): s.a, s.a_5 = a, a_5
    @staticmethod
    def from_(r):
        a_5 = _mm256_permutevar8x32_epi32(_mm256_add_epi32(r.v, _mm256_slli_epi32(r.v, 2)), _mm256_set_epi32(4, 3, 2, 1, 1, 1, 1, 1))
        a = _mm256_blend_epi32(r.v, a_5, 0b11100000)
        a_5 = _mm256_permute2x128_si256(a_5, a_5, 0)
        return PrecomputedMultiplier(a, a_5)
    def __mul__(s, other): return Aligned130(s.a) * other
def adc(v1, v0):
    v0 = _mm256_add_epi64(_mm256_and_si256(v0, _mm256_set_epi64x(-1, 0x3ffffff, 0x3ffffff, 0x3ffffff)),
                          _mm256_permute4x64_epi64(_mm256_srlv_epi64(v0, _mm256_set_epi64x(64, 26, 26, 26)), set02(2, 1, 0, 3)))
    v1 = _mm256_add_epi64(v1, _mm256_permute4x64_epi64(_mm256_srli_epi64(v0, 26), set02(2, 1, 0, 3)))
    chain = _mm256_and_si256(v0, _mm256_set_epi64x(0x3ffffff, -1, -1, -1))
    return v1, chain
def red(v1, v0):
    t = _mm256_srlv_epi64(v1, _mm256_set_epi64x(64, 64, 64, 26))
    red_0 = _mm256_add_epi64(_mm256_add_epi64(v0, t), _mm256_slli_epi64(t, 2))
    red_1 = _mm256_and_si256(v1, _mm256_set_epi64x(0, 0, 0, 0x3ffffff))
    return red_1, red_0
class Unreduced130:
    def __init__(s, v0, v1): s.v0, s.v1 = v0, v1
    def reduce(s):
        red_1, red_0 = adc(s.v1, s.v0)
        red_1, red_0 = red(red_1, red_0)
        red_1, red_0 = adc(red_1, red_0)
        return Aligned130(_mm256_blend_epi32(
            _mm256_permutevar8x32_epi32(red_0, _mm256_set_epi32(0, 6, 4, 0, 6, 4, 2, 0)),
            _mm256_permutevar8x32_epi32(red_1, _mm256_set_epi32(0, 6, 4, 0, 6, 4, 2, 0)), 0x90))
class Aligned2x130:
    def __init__(s, v0, v1): s.v0, s.v1 = v0, v1
    @staticmethod
    def from_blocks(src): return Aligned2x130(Aligned130.from_block(src[0]), Aligned130.from_block(src[1]))
    def __add__(s, other): return Aligned2x130(s.v0 + other, s.v1)
    def mul_and_sum(s, r1, r2):
        x = s; r15 = r1.a_5; r25 = r2.a_5; r1 = r1.a; r2 = r2.a
        v0 = _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x.v0.v, _mm256_set_epi64x(4, 3, 2, 1)), _mm256_permutevar8x32_epi32(r2, _mm256_set1_epi64x(7)))
        v1 = _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x.v1.v, _mm256_set_epi64x(4, 3, 2, 1)), _mm256_permutevar8x32_epi32(r1, _mm256_set1_epi64x(7)))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(_mm256_permute4x64_epi64(x.v0.v, set02(0, 2, 2, 1)), _mm256_permutevar8x32_epi32(r2, _mm256_set_epi64x(3, 6, 5, 6))))
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(_mm256_permute4x64_epi64(x.v1.v, set02(0, 2, 2, 1)), _mm256_permutevar8x32_epi32(r1, _mm256_set_epi64x(3, 6, 5, 6))))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x.v0.v, _mm256_set_epi64x(1, 1, 3, 3)), _mm256_permutevar8x32_epi32(r2, _mm256_set_epi64x(2, 1, 6, 5))))
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x.v1.v, _mm256_set_epi64x(1, 1, 3, 3)), _mm256_permutevar8x32_epi32(r1, _mm256_set_epi64x(2, 1, 6, 5))))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x.v0.v, _mm256_set_epi64x(3, 2, 1, 0)), _mm256_broadcastd_epi32(_mm256_castsi256_si128(r2))))
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x.v1.v, _mm256_set_epi64x(3, 2, 1, 0)), _mm256_broadcastd_epi32(_mm256_castsi256_si128(r1))))
        t0 = _mm256_permute4x64_epi64(x.v0.v, set02(1, 0, 0, 2))
        t1 = _mm256_permute4x64_epi64(x.v1.v, set02(1, 0, 0, 2))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(t0, _mm256_blend_epi32(_mm256_permutevar8x32_epi32(r2, _mm256_set_epi64x(1, 2, 1, 1)), r25, 0b00000011)))
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(t1, _mm256_blend_epi32(_mm256_permutevar8x32_epi32(r1, _mm256_set_epi64x(1, 2, 1, 1)), r15, 0b00000011)))
        v0 = _mm256_add_epi64(v0, v1)
        t0 = _mm256_mul_epu32(t0, r2)
        t1 = _mm256_mul_epu32(t1, r1)
        v1 = _mm256_add_epi64(t0, t1)
        t0 = _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x.v0.v, _mm256_set_epi64x(3, 2, 1, 0)), _mm256_permutevar8x32_epi32(r2, _mm256_set_epi64x(1, 2, 3, 4)))
        t1 = _mm256_mul_epu32(_mm256_permutevar8x32_epi32(x.v1.v, _mm256_set_epi64x(3, 2, 1, 0)), _mm256_permutevar8x32_epi32(r1, _mm256_set_epi64x(1, 2, 3, 4)))
        t0 = _mm256_add_epi64(t0, t1)
        t0 = _mm256_add_epi64(t0, _mm256_permute4x64_epi64(t0, set02(1, 0, 3, 2)))
        t0 = _mm256_add_epi64(t0, _mm256_permute4x64_epi64(t0, set02(2, 3, 0, 1)))
        v1 = _mm256_add_epi64(v1, t0)
        return Unreduced130(v0, v1)
class SpacedMultiplier4x130:
    def __init__(s, v0, v1, r1): s.v0, s.v1, s.r1 = v0, v1, r1
    @staticmethod
    def new(r1, r2):
        r3 = (r2 * r1).reduce()
        r4 = (r2 * r2).reduce()
        v0 = _mm256_blend_epi32(r3.v, _mm256_permutevar8x32_epi32(r2.a, _mm256_set_epi32(4, 3, 1, 0, 0, 0, 0, 0)), 0b11100000)
        v1 = _mm256_blend_epi32(r4.v, _mm256_permutevar8x32_epi32(r2.a, _mm256_set_epi32(4, 2, 0, 0, 0, 0, 0, 0)), 0b11100000)
        return SpacedMultiplier4x130(v0, v1, r1), PrecomputedMultiplier.from_(r4)
class Aligned4x130:
    def __init__(s, v0, v1, v2): s.v0, s.v1, s.v2 = v0, v1, v2
    def copie(s): return Aligned4x130(list(s.v0), list(s.v1), list(s.v2))
    @staticmethod
    def from_blocks(src):  # src : 4 blocs de 16 octets ; lo = blocs 0 et 1, hi = blocs 2 et 3
        blocks_23 = _mm256_loadu_si256(src[2] + src[3])
        blocks_01 = _mm256_loadu_si256(src[0] + src[1])
        return Aligned4x130.from_loaded_blocks(blocks_01, blocks_23)
    @staticmethod
    def from_loaded_blocks(blocks_01, blocks_23):
        mask_26 = _mm256_set1_epi32(0x3ffffff)
        set_hibit = _mm256_set1_epi32(1 << 24)
        a0 = _mm256_permute4x64_epi64(_mm256_unpackhi_epi64(blocks_01, blocks_23), set02(3, 1, 2, 0))
        a1 = _mm256_permute4x64_epi64(_mm256_unpacklo_epi64(blocks_01, blocks_23), set02(3, 1, 2, 0))
        v2 = _mm256_or_si256(_mm256_srli_epi64(a0, 40), set_hibit)
        a2 = _mm256_or_si256(_mm256_srli_epi64(a1, 46), _mm256_slli_epi64(a0, 18))
        v1 = _mm256_and_si256(_mm256_blend_epi32(_mm256_srli_epi64(a1, 26), a2, 0xAA), mask_26)
        v0 = _mm256_and_si256(_mm256_blend_epi32(a1, _mm256_slli_epi64(a2, 26), 0xAA), mask_26)
        return Aligned4x130(v0, v1, v2)
    def __add__(s, o): return Aligned4x130(_mm256_add_epi32(s.v0, o.v0), _mm256_add_epi32(s.v1, o.v1), _mm256_add_epi32(s.v2, o.v2))
    def mul_r(s, other):  # Mul<PrecomputedMultiplier> for &Aligned4x130
        x = s.copie(); y = other.a; z = other.a_5
        ord_ = _mm256_set_epi32(6, 7, 4, 5, 2, 3, 0, 1)
        t0 = _mm256_permute4x64_epi64(y, set02(0, 0, 0, 0))
        t1 = _mm256_permute4x64_epi64(y, set02(1, 1, 1, 1))
        v0 = _mm256_mul_epu32(x.v0, t0); v1 = _mm256_mul_epu32(x.v1, t0); v4 = _mm256_mul_epu32(x.v2, t0)
        v2 = _mm256_mul_epu32(x.v0, t1); v3 = _mm256_mul_epu32(x.v1, t1)
        t0 = _mm256_permutevar8x32_epi32(t0, ord_); t1 = _mm256_permutevar8x32_epi32(t1, ord_)
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(x.v0, t0)); v2 = _mm256_add_epi64(v2, _mm256_mul_epu32(x.v1, t0))
        v3 = _mm256_add_epi64(v3, _mm256_mul_epu32(x.v0, t1)); v4 = _mm256_add_epi64(v4, _mm256_mul_epu32(x.v1, t1))
        t2 = _mm256_permute4x64_epi64(y, set02(2, 2, 2, 2))
        v4 = _mm256_add_epi64(v4, _mm256_mul_epu32(x.v0, t2))
        x.v0 = _mm256_permutevar8x32_epi32(x.v0, ord_); x.v1 = _mm256_permutevar8x32_epi32(x.v1, ord_)
        t2 = _mm256_permutevar8x32_epi32(t2, ord_)
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(x.v1, t2)); v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(x.v2, t2))
        v3 = _mm256_add_epi64(v3, _mm256_mul_epu32(x.v0, t0)); v4 = _mm256_add_epi64(v4, _mm256_mul_epu32(x.v1, t0))
        t0 = _mm256_permutevar8x32_epi32(t0, ord_); t1 = _mm256_permutevar8x32_epi32(t1, ord_)
        v2 = _mm256_add_epi64(v2, _mm256_mul_epu32(x.v0, t0)); v3 = _mm256_add_epi64(v3, _mm256_mul_epu32(x.v1, t0))
        v4 = _mm256_add_epi64(v4, _mm256_mul_epu32(x.v0, t1))
        t0 = _mm256_permute4x64_epi64(y, set02(3, 3, 3, 3))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(x.v0, t0)); v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(x.v1, t0))
        v2 = _mm256_add_epi64(v2, _mm256_mul_epu32(x.v2, t0))
        t0 = _mm256_permutevar8x32_epi32(t0, ord_)
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(x.v0, t0)); v2 = _mm256_add_epi64(v2, _mm256_mul_epu32(x.v1, t0))
        v3 = _mm256_add_epi64(v3, _mm256_mul_epu32(x.v2, t0))
        x.v1 = _mm256_permutevar8x32_epi32(x.v1, ord_)
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(x.v1, t0)); v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(x.v2, z))
        return Unreduced4x130(v0, v1, v2, v3, v4)
    def mul_m(s, m):  # Mul<SpacedMultiplier4x130> for Aligned4x130
        x = s.copie(); r1 = m.r1.a
        v0 = _mm256_unpacklo_epi32(m.v0, m.v1); v1 = _mm256_unpackhi_epi32(m.v0, m.v1)
        ord_ = _mm256_set_epi32(1, 0, 6, 7, 2, 0, 3, 1)
        m_r_0 = _mm256_blend_epi32(_mm256_permutevar8x32_epi32(r1, ord_), _mm256_permutevar8x32_epi32(v0, ord_), 0b00111111)
        ord_ = _mm256_set_epi32(3, 2, 4, 5, 2, 0, 3, 1)
        m_r_2 = _mm256_blend_epi32(_mm256_permutevar8x32_epi32(r1, ord_), _mm256_permutevar8x32_epi32(v1, ord_), 0b00111111)
        ord_ = _mm256_set_epi32(1, 4, 6, 6, 2, 4, 3, 5)
        m_r_4 = _mm256_blend_epi32(_mm256_blend_epi32(_mm256_permutevar8x32_epi32(r1, ord_), _mm256_permutevar8x32_epi32(v1, ord_), 0b00010000),
                                   _mm256_permutevar8x32_epi32(v0, ord_), 0b00101111)
        v0 = _mm256_mul_epu32(x.v0, m_r_0); v1 = _mm256_mul_epu32(x.v1, m_r_0); v2 = _mm256_mul_epu32(x.v0, m_r_2)
        v3 = _mm256_mul_epu32(x.v1, m_r_2); v4 = _mm256_mul_epu32(x.v0, m_r_4)
        ord_ = _mm256_set_epi32(6, 7, 4, 5, 2, 3, 0, 1)
        m_r_1 = _mm256_permutevar8x32_epi32(m_r_0, ord_); m_r_3 = _mm256_permutevar8x32_epi32(m_r_2, ord_)
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(x.v0, m_r_1)); v2 = _mm256_add_epi64(v2, _mm256_mul_epu32(x.v1, m_r_1))
        v3 = _mm256_add_epi64(v3, _mm256_mul_epu32(x.v0, m_r_3)); v4 = _mm256_add_epi64(v4, _mm256_mul_epu32(x.v1, m_r_3))
        v4 = _mm256_add_epi64(v4, _mm256_mul_epu32(x.v2, m_r_0))
        x.v0 = _mm256_permutevar8x32_epi32(x.v0, ord_)
        v2 = _mm256_add_epi64(v2, _mm256_mul_epu32(x.v0, m_r_0)); v3 = _mm256_add_epi64(v3, _mm256_mul_epu32(x.v0, m_r_1))
        v4 = _mm256_add_epi64(v4, _mm256_mul_epu32(x.v0, m_r_2))
        m_5r_3 = _mm256_add_epi32(m_r_3, _mm256_slli_epi32(m_r_3, 2)); m_5r_4 = _mm256_add_epi32(m_r_4, _mm256_slli_epi32(m_r_4, 2))
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(x.v0, m_5r_3)); v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(x.v1, m_5r_4))
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(x.v0, m_5r_4)); v2 = _mm256_add_epi64(v2, _mm256_mul_epu32(x.v2, m_5r_3))
        v3 = _mm256_add_epi64(v3, _mm256_mul_epu32(x.v2, m_5r_4))
        x.v1 = _mm256_permutevar8x32_epi32(x.v1, ord_)
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(x.v1, m_5r_3)); v2 = _mm256_add_epi64(v2, _mm256_mul_epu32(x.v1, m_5r_4))
        v3 = _mm256_add_epi64(v3, _mm256_mul_epu32(x.v1, m_r_0)); v4 = _mm256_add_epi64(v4, _mm256_mul_epu32(x.v1, m_r_1))
        m_5r_1 = _mm256_permutevar8x32_epi32(m_5r_4, ord_); m_5r_2 = _mm256_permutevar8x32_epi32(m_5r_3, ord_)
        v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(x.v1, m_5r_2)); v0 = _mm256_add_epi64(v0, _mm256_mul_epu32(x.v2, m_5r_1))
        v1 = _mm256_add_epi64(v1, _mm256_mul_epu32(x.v2, m_5r_2))
        return Unreduced4x130(v0, v1, v2, v3, v4)
class Unreduced4x130:
    def __init__(s, v0, v1, v2, v3, v4): s.v0, s.v1, s.v2, s.v3, s.v4 = v0, v1, v2, v3, v4
    def reduce(s):
        x = s; mask_26 = _mm256_set1_epi64x(0x3ffffff)
        def adc_(x1, x0): return _mm256_add_epi64(x1, _mm256_srli_epi64(x0, 26)), _mm256_and_si256(x0, mask_26)
        def red_(x4, x0):
            y0 = _mm256_add_epi64(x0, _mm256_mul_epu32(_mm256_srli_epi64(x4, 26), _mm256_set1_epi64x(5)))
            return _mm256_and_si256(x4, mask_26), y0
        red_1, red_0 = adc_(x.v1, x.v0)
        red_4, red_3 = adc_(x.v4, x.v3)
        red_2, red_1 = adc_(x.v2, red_1)
        red_4, red_0 = red_(red_4, red_0)
        red_3, red_2 = adc_(red_3, red_2)
        red_1, red_0 = adc_(red_1, red_0)
        red_4, red_3 = adc_(red_4, red_3)
        return Aligned4x130(_mm256_blend_epi32(red_0, _mm256_slli_epi64(red_2, 32), 0b10101010),
                            _mm256_blend_epi32(red_1, _mm256_slli_epi64(red_3, 32), 0b10101010), red_4)
    def sum(s):
        x = s
        v0 = _mm256_add_epi64(_mm256_unpackhi_epi64(x.v0, x.v1), _mm256_unpacklo_epi64(x.v0, x.v1))
        v1 = _mm256_add_epi64(_mm256_unpackhi_epi64(x.v2, x.v3), _mm256_unpacklo_epi64(x.v2, x.v3))
        v0 = _mm256_add_epi64(_mm256_inserti128_si256(v0, _mm256_castsi256_si128(v1), 1),
                              _mm256_inserti128_si256(v1, _mm256_extractf128_si256(v0, 1), 0))
        v1 = _mm256_add_epi64(x.v4, _mm256_permute4x64_epi64(x.v4, set02(1, 0, 3, 2)))
        v1 = _mm256_add_epi64(v1, _mm256_permute4x64_epi64(v1, set02(0, 0, 0, 1)))
        return Unreduced130(v0, v1)
def prepare_keys(key):
    key = _mm256_loadu_si256(key)
    k = _mm256_and_si256(_mm256_permutevar8x32_epi32(key, _mm256_set_epi32(3, 7, 2, 6, 1, 5, 0, 4)), _mm256_set_epi32(0, -1, 0, -1, 0, -1, 0, -1))
    r = Aligned130.new(_mm256_and_si256(key, _mm256_set_epi32(0, 0, 0, 0, 0x0ffffffc, 0x0ffffffc, 0x0ffffffc, 0x0fffffff)))
    return k, PrecomputedMultiplier.from_(r)
def propagate_carry(x):
    t = _mm256_permutevar8x32_epi32(_mm256_srli_epi32(x, 26), _mm256_set_epi32(7, 7, 7, 3, 2, 1, 0, 4))
    return _mm256_add_epi32(_mm256_add_epi32(_mm256_and_si256(x, _mm256_set_epi32(0, 0, 0, 0x3ffffff, 0x3ffffff, 0x3ffffff, 0x3ffffff, 0x3ffffff)), t),
                            _mm256_permutevar8x32_epi32(_mm256_slli_epi32(t, 2), _mm256_set_epi32(7, 7, 7, 7, 7, 7, 7, 0)))
def propagate_carry_32(x):
    return _mm256_add_epi64(_mm256_and_si256(x, _mm256_set_epi32(0, -1, 0, -1, 0, -1, 0, -1)),
                            _mm256_permute4x64_epi64(_mm256_and_si256(_mm256_srli_epi64(x, 32), _mm256_set_epi64x(0, -1, -1, -1)), set02(2, 1, 0, 3)))
def key_add(k, xa):  # Add<Aligned130> for AdditionKey
    x = _mm256_and_si256(xa.v, _mm256_set_epi32(0, 0, 0, -1, -1, -1, -1, -1))
    for _ in range(5): x = propagate_carry(x)
    g = _mm256_add_epi32(x, _mm256_set_epi32(0, 0, 0, 0, 0, 0, 0, 5))
    for _ in range(4): g = propagate_carry(g)
    g = _mm256_sub_epi32(g, _mm256_set_epi32(0, 0, 0, 1 << 26, 0, 0, 0, 0))
    mask = _mm256_permutevar8x32_epi32(_mm256_sub_epi32(_mm256_srli_epi32(g, 32 - 1), _mm256_set1_epi32(1)), _mm256_set1_epi32(4))
    x = _mm256_or_si256(_mm256_and_si256(x, _mm256_xor_si256(mask, _mm256_set1_epi32(-1))), _mm256_and_si256(g, mask))
    x = _mm256_or_si256(_mm256_srlv_epi32(x, _mm256_set_epi32(32, 32, 32, 32, 18, 12, 6, 0)),
                        _mm256_permutevar8x32_epi32(_mm256_sllv_epi32(x, _mm256_set_epi32(32, 32, 32, 8, 14, 20, 26, 32)), _mm256_set_epi32(7, 7, 7, 7, 4, 3, 2, 1)))
    x = _mm256_add_epi64(_mm256_permutevar8x32_epi32(x, _mm256_set_epi32(7, 3, 7, 2, 7, 1, 7, 0)), k)
    for _ in range(3): x = propagate_carry_32(x)
    x = _mm256_permutevar8x32_epi32(x, _mm256_set_epi32(7, 7, 7, 7, 6, 4, 2, 0))
    return _mm256_castsi256_si128(x)
def key_tag(k): return _mm256_castsi256_si128(_mm256_permutevar8x32_epi32(k, _mm256_set_epi32(0, 0, 0, 0, 6, 4, 2, 0)))

# ---------- avx2.rs : l'automate ----------
class State:
    def __init__(s, key):
        s.k, s.r1 = prepare_keys(key)
        s.r2 = PrecomputedMultiplier.from_((s.r1 * s.r1).reduce())
        s.initialized = None; s.cached = [bytes(16)] * 4; s.n = 0; s.partial = None
    def compute_par_blocks(s, blocks):
        assert s.partial is None and s.n == 0
        s.process_blocks(Aligned4x130.from_blocks(blocks))
    def compute_block(s, block, partial):
        if partial:
            assert s.partial is None
            s.partial = block; return
        s.cached[s.n] = block
        if s.n < 3: s.n += 1; return
        s.n = 0
        s.process_blocks(Aligned4x130.from_blocks(s.cached))
    def process_blocks(s, blocks):
        if s.initialized is not None:
            p, m, r4 = s.initialized
            s.initialized = ((p.mul_r(r4)).reduce() + blocks, m, r4)
        else:
            m, r4 = SpacedMultiplier4x130.new(s.r1, s.r2)
            s.initialized = (blocks, m, r4)
    def finalize(s):
        assert s.n < 4
        data = s.cached[:]
        p = None
        if s.initialized is not None:
            pp, m, _ = s.initialized; s.initialized = None
            p = pp.mul_m(m).sum().reduce()
        if s.n >= 2:
            c = Aligned2x130.from_blocks(data[:2])
            if p is not None: c = c + p
            p = c.mul_and_sum(s.r1, s.r2).reduce(); data = data[2:]; s.n -= 2
        if s.n == 1:
            c = Aligned130.from_block(data[0])
            if p is not None: c = c + p
            p = (c * s.r1).reduce(); s.n -= 1
        if s.partial is not None:
            c = Aligned130.from_partial_block(s.partial)
            if p is not None: c = c + p
            p = (c * s.r1).reduce()
        return _mm_storeu_si128(key_add(s.k, p) if p is not None else key_tag(s.k))
    # UhfBackend
    def proc_par_blocks(s, blocks):
        if s.n == 0: s.compute_par_blocks(blocks)
        else:
            for b in blocks: s.compute_block(b, False)

def ref(key, msg):
    r = int.from_bytes(key[:16], "little") & 0x0ffffffc0ffffffc0ffffffc0fffffff
    sk = int.from_bytes(key[16:], "little"); a = 0
    for i in range(0, len(msg), 16): a = (a + int.from_bytes(msg[i:i + 16] + b"\x01", "little")) * r % P
    return ((a + sk) % 2**128).to_bytes(16, "little")
def crate(key, msg):  # blocs pleins par proc_block ou proc_par_blocks au hasard, puis le bloc partiel (compute_unpadded)
    st = State(key); n = len(msg) // 16; blocs = [msg[16 * i:16 * i + 16] for i in range(n)]; i = 0
    while i < n:
        if n - i >= 4 and rng.random() < 0.6: st.proc_par_blocks(blocs[i:i + 4]); i += 4
        else: st.compute_block(blocs[i], False); i += 1
    if len(msg) > 16 * n:
        b = bytearray(16); rest = msg[16 * n:]; b[:len(rest)] = rest; b[len(rest)] = 1; st.compute_block(bytes(b), True)
    return st.finalize()
k = bytes.fromhex("85d6be7857556d337f4452fe42d506a80103808afb0db2fd4abff6af4149f51b")
if ref(k, b"Cryptographic Forum Research Group").hex() != "a8061dc1305136c6c22b8baf0c0127a9": ecart("RFC 8439 § 2.5.2, référence")
if crate(k, b"Cryptographic Forum Research Group") != ref(k, b"Cryptographic Forum Research Group"): ecart("RFC 8439 § 2.5.2, crate")
# entrées qui ont fait tomber d'anciennes versions du moteur AVX2 (src/fuzz/ de la crate) : clé = 32 premiers octets
import os
crashes = sys.argv[2] if len(sys.argv) > 2 else ""
rejoues = 0
if crashes:
    for nom in sorted(os.listdir(crashes)):
        data = open(os.path.join(crashes, nom), "rb").read()
        if len(data) < 32: continue
        rejoues += 1
        if crate(data[:32], data[32:]) != ref(data[:32], data[32:]): ecart(f"entrée de fuzzing {nom}")
N = int(sys.argv[1]) if len(sys.argv) > 1 else 20_000
extremes = [bytes(32), b"\xff" * 32, b"\xff" * 16 + bytes(16), bytes(16) + b"\xff" * 16]
for n in range(N):
    key = extremes[n % 4] if n < 40 else rng.choice([rng.randbytes(32), b"\xff" * 16 + rng.randbytes(16)])
    L = rng.choice([0, 1, 15, 16, 17, 32, 48, 63, 64, 65, 80, 112, 127, 128, 129, rng.randrange(0, 600)])
    msg = rng.choice([rng.randbytes(L), b"\xff" * L, bytes(L)])
    if crate(key, msg) != ref(key, msg): ecart(f"étiquette, clé {key.hex()}, {L} octets")
    if ecarts > 5: break
# réduction finale seule (AdditionKey + Aligned130) : accumulateurs près de p et au-delà, limbes jusqu'à 2^26 + 2^6
finales = 0
for n in range(N):
    key = rng.randbytes(32); kk, _ = prepare_keys(key)
    if rng.random() < 0.5:
        limbes = [rng.randrange(2**26 - 8, 2**26 + 64)] + [rng.choice([2**26 - 1, rng.randrange(2**26 - 2, 2**26 + 64)]) for _ in range(4)]
    else:
        limbes = [rng.randrange(2**26 + 64) for _ in range(5)]
    hv = sum(x << (26 * i) for i, x in enumerate(limbes))
    if hv >= 2**130 + 2**130: continue
    tag = _mm_storeu_si128(key_add(kk, Aligned130(limbes + [rng.getrandbits(32) for _ in range(3)])))
    finales += 1
    if tag != ((hv % P + int.from_bytes(key[16:], "little")) % 2**128).to_bytes(16, "little"): ecart(f"réduction finale, limbes {limbes}")
    if ecarts > 5: break
if debordements: ecart(f"{debordements} additions de voie ont débordé")
print(f"poly1305 (moteur AVX2) : vecteur de la RFC 8439 § 2.5.2 ; {N} tirages (longueurs autour de 16, 32, 64 et 128 octets, "
      f"chemin rapide et lent au hasard, clés et messages extrêmes) ; "
      f"{finales} réductions finales seules près de p et au-delà ; {rejoues} entrées de fuzzing rejouées ; débordements de voie : {debordements} ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
