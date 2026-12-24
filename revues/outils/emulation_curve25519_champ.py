"""Lancer : python -I -X utf8 -B revues/outils/emulation_curve25519_champ.py [tirages, 20 000 par défaut].
curve25519-dalek 5.1.0, moteur série u64 (backend/serial/u64/field.rs) : FieldElement51 refait entier pour entier,
avec contrôle de chaque débordement de u64 et de u128, comparé à l'arithmétique modulo p = 2^255 - 19."""
import random, sys
P = 2**255 - 19
M51 = (1 << 51) - 1
U64, U128 = 2**64, 2**128
def chk64(x):
    assert 0 <= x < U64, "débordement u64"; return x
def chk128(x):
    assert 0 <= x < U128, "débordement u128"; return x
P_LIMBS = [(1 << 51) - 19] + [(1 << 51) - 1] * 4
SIXTEEN_P = [16 * l for l in P_LIMBS]
def val(l): return sum(x << (51 * i) for i, x in enumerate(l))
def reduce(l):
    c = [x >> 51 for x in l]; l = [x & M51 for x in l]
    l[0] = chk64(l[0] + c[4] * 19)
    for i in range(1, 5): l[i] = chk64(l[i] + c[i - 1])
    return l
def add(a, b): return [chk64(x + y) for x, y in zip(a, b)]
def sub(a, b):
    t = []
    for i in range(5):
        s = chk64(a[i] + SIXTEEN_P[i]); assert s >= b[i], "sous-débordement"; t.append(s - b[i])
    return reduce(t)
def neg(a):
    t = []
    for i in range(5):
        assert SIXTEEN_P[i] >= a[i], "sous-débordement"; t.append(SIXTEEN_P[i] - a[i])
    return reduce(t)
def carry_chain(c):
    out = [0] * 5
    for i in range(4):
        c[i + 1] = chk128(c[i + 1] + ((c[i] >> 51) % U64)); out[i] = (c[i] % U64) & M51
    carry = (c[4] >> 51); assert carry < U64; out[4] = (c[4] % U64) & M51
    out[0] = chk64(out[0] + chk64(carry * 19))
    out[1] = chk64(out[1] + (out[0] >> 51)); out[0] &= M51
    return out
def mul(a, b):
    for x in a + b: assert x < (1 << 54), "précondition"
    b19 = [None] + [chk64(b[i] * 19) for i in range(1, 5)]
    m = lambda x, y: x * y
    c = [m(a[0],b[0]) + m(a[4],b19[1]) + m(a[3],b19[2]) + m(a[2],b19[3]) + m(a[1],b19[4]),
         m(a[1],b[0]) + m(a[0],b[1]) + m(a[4],b19[2]) + m(a[3],b19[3]) + m(a[2],b19[4]),
         m(a[2],b[0]) + m(a[1],b[1]) + m(a[0],b[2]) + m(a[4],b19[3]) + m(a[3],b19[4]),
         m(a[3],b[0]) + m(a[2],b[1]) + m(a[1],b[2]) + m(a[0],b[3]) + m(a[4],b19[4]),
         m(a[4],b[0]) + m(a[3],b[1]) + m(a[2],b[2]) + m(a[1],b[3]) + m(a[0],b[4])]
    return carry_chain([chk128(x) for x in c])
def square(a):
    for x in a: assert x < (1 << 54), "précondition"
    a3, a4 = chk64(19 * a[3]), chk64(19 * a[4])
    c = [a[0]*a[0] + 2*(a[1]*a4 + a[2]*a3), a[3]*a3 + 2*(a[0]*a[1] + a[2]*a4),
         a[1]*a[1] + 2*(a[0]*a[2] + a[4]*a3), a[4]*a4 + 2*(a[0]*a[3] + a[1]*a[2]),
         a[2]*a[2] + 2*(a[0]*a[4] + a[1]*a[3])]
    return carry_chain([chk128(x) for x in c])
def square2(a): return [chk64(2 * x) for x in square(a)]
def from_bytes(b):
    ld = lambda i: int.from_bytes(b[i:i + 8], 'little')
    return [ld(0) & M51, (ld(6) >> 3) & M51, (ld(12) >> 6) & M51, (ld(19) >> 1) & M51, (ld(24) >> 12) & M51]
def to_bytes(l):
    l = reduce(l)
    q = (l[0] + 19) >> 51
    for i in range(1, 5): q = (l[i] + q) >> 51
    l[0] = chk64(l[0] + 19 * q)
    for i in range(4): l[i + 1] = chk64(l[i + 1] + (l[i] >> 51)); l[i] &= M51
    l[4] &= M51
    v = val(l); assert v < 2**255
    return v.to_bytes(32, 'little')
rng = random.Random(23122026)
def alea(bits):
    return [rng.randrange(1 << bits) for _ in range(5)]
ecarts = 0
N = int(sys.argv[1]) if len(sys.argv) > 1 else 20000
bornes = [[(1 << 54) - 1] * 5, [0] * 5, P_LIMBS[:], [M51] * 5, [(1 << 51) + (1 << 13)] * 5]
for n in range(N):
    a = bornes[n] if n < len(bornes) else alea(rng.choice([51, 52, 53, 54]))
    b = bornes[-1 - n] if n < len(bornes) else alea(rng.choice([51, 52, 53, 54]))
    A, B = val(a) % P, val(b) % P
    if val(mul(a, b)) % P != A * B % P: ecarts += 1
    if val(square(a)) % P != A * A % P: ecarts += 1
    if val(square2(a)) % P != 2 * A * A % P: ecarts += 1
    # entrées réduites (moins de 2^(51 + epsilon)) pour la soustraction et l'opposé, comme dans la crate
    ra, rb = mul(a, [1, 0, 0, 0, 0]), mul(b, [1, 0, 0, 0, 0])
    if val(sub(ra, rb)) % P != (A - B) % P: ecarts += 1
    if val(neg(ra)) % P != (-A) % P: ecarts += 1
    s = add(ra, rb)
    if val(s) % P != (A + B) % P: ecarts += 1
    out = to_bytes(mul(s, ra))
    if int.from_bytes(out, 'little') != (A + B) * A % P: ecarts += 1
    raw = bytes(rng.randrange(256) for _ in range(32))
    if val(from_bytes(raw)) != int.from_bytes(raw, 'little') & (2**255 - 1): ecarts += 1
# to_bytes canonique aux bords : p, p + 1, 2p - 1 (limbes non réduites), p - 1
for v in (P, P + 1, 2 * P - 1, P - 1, 2**255 - 1):
    l = [(v >> (51 * i)) & M51 for i in range(5)]
    l[4] = v >> 204  # la dernière limbe peut dépasser 51 bits
    if int.from_bytes(to_bytes(l), 'little') != v % P: ecarts += 1
print(f"FieldElement51 : {N} tirages (dont les bornes 2^54 - 1 et p), aucun débordement ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
