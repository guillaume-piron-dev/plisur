"""Lancer : python -I -X utf8 -B revues/outils/emulation_curve25519_scalaire.py [tirages, 20 000 par défaut].
curve25519-dalek 5.1.0, moteur série u64 (backend/serial/u64/scalar.rs) : Scalar52 refait entier pour entier, avec
contrôle de chaque débordement de u64 et de u128, comparé à l'arithmétique modulo l = 2^252 + 27742317777372353535851937790883648493.
Constantes L, LFACTOR, R et RR copiées de backend/serial/u64/constants.rs, et elles-mêmes vérifiées."""
import random, sys
LL = 2**252 + 27742317777372353535851937790883648493
M52 = (1 << 52) - 1
U64, U128 = 2**64, 2**128
def chk64(x):
    assert 0 <= x < U64, "débordement u64"; return x
def chk128(x):
    assert 0 <= x < U128, "débordement u128"; return x
L = [0x0002631a5cf5d3ed, 0x000dea2f79cd6581, 0x000000000014def9, 0x0000000000000000, 0x0000100000000000]
LFACTOR = 0x51da312547e1b
R = [0x000f48bd6721e6ed, 0x0003bab5ac67e45a, 0x000fffffeb35e51b, 0x000fffffffffffff, 0x00000fffffffffff]
RR = [0x0009d265e952d13b, 0x000d63c715bea69f, 0x0005be65cb687604, 0x0003dceec73d217f, 0x000009411b7c309a]
def val(l): return sum(x << (52 * i) for i, x in enumerate(l))
ecarts = 0
# les constantes elles-mêmes
if val(L) != LL: ecarts += 1
if (LFACTOR * L[0] + 1) % 2**52 != 0: ecarts += 1        # LFACTOR = -l^-1 mod 2^52
if val(R) != 2**260 % LL or val(RR) != (2**260) ** 2 % LL: ecarts += 1
def limbs(v): return [(v >> (52 * i)) & M52 for i in range(5)]
def from_bytes(b):
    w = [int.from_bytes(b[8 * i:8 * i + 8], 'little') for i in range(4)]
    s = [w[0] & M52, ((w[0] >> 52) | (w[1] << 12)) & M52, ((w[1] >> 40) | (w[2] << 24)) & M52,
         ((w[2] >> 28) | (w[3] << 36)) & M52, (w[3] >> 16) & ((1 << 48) - 1)]
    return s  # les décalages à gauche sont faits sur u64 : le masque garde les 52 bits voulus
def to_bytes(s):
    return val(s).to_bytes(33, 'little')[:32] if val(s) < 2**256 else None
def sub(a, b):
    d = [0] * 5; borrow = 0
    for i in range(5):
        borrow = (a[i] - (chk64(b[i] + (borrow >> 63)))) % U64
        d[i] = borrow & M52
    cond = borrow >> 63
    carry = 0
    for i in range(5):
        carry = chk64((carry >> 52) + d[i] + (L[i] if cond else 0)); d[i] = carry & M52
    return d
def add(a, b):
    s = [0] * 5; carry = 0
    for i in range(5):
        carry = chk64(a[i] + b[i] + (carry >> 52)); s[i] = carry & M52
    return sub(s, L)
def mul_internal(a, b):
    z = [0] * 9
    for i in range(5):
        for j in range(5): z[i + j] += a[i] * b[j]
    return [chk128(x) for x in z]
def square_internal(a):
    aa = [chk64(2 * a[i]) for i in range(4)]
    z = [a[0]*a[0], aa[0]*a[1], aa[0]*a[2] + a[1]*a[1], aa[0]*a[3] + aa[1]*a[2], aa[0]*a[4] + aa[1]*a[3] + a[2]*a[2],
         aa[1]*a[4] + aa[2]*a[3], aa[2]*a[4] + a[3]*a[3], aa[3]*a[4], a[4]*a[4]]
    return [chk128(x) for x in z]
def montgomery_reduce(lm):
    def part1(s):
        s = chk128(s); p = ((s % U64) * LFACTOR % U64) & M52
        return chk128(s + p * L[0]) >> 52, p
    def part2(s):
        s = chk128(s); return s >> 52, s % U64 & M52
    l = L
    c, n0 = part1(lm[0])
    c, n1 = part1(c + lm[1] + n0 * l[1])
    c, n2 = part1(c + lm[2] + n0 * l[2] + n1 * l[1])
    c, n3 = part1(c + lm[3] + n1 * l[2] + n2 * l[1])
    c, n4 = part1(c + lm[4] + n0 * l[4] + n2 * l[2] + n3 * l[1])
    c, r0 = part2(c + lm[5] + n1 * l[4] + n3 * l[2] + n4 * l[1])
    c, r1 = part2(c + lm[6] + n2 * l[4] + n4 * l[2])
    c, r2 = part2(c + lm[7] + n3 * l[4])
    c, r3 = part2(c + lm[8] + n4 * l[4])
    r4 = c; assert r4 < U64
    return sub([r0, r1, r2, r3, r4], l)
def mul(a, b): return montgomery_reduce(mul_internal(montgomery_reduce(mul_internal(a, b)), RR))
def square(a): return montgomery_reduce(mul_internal(montgomery_reduce(square_internal(a)), RR))
def from_bytes_wide(b):
    w = [int.from_bytes(b[8 * i:8 * i + 8], 'little') for i in range(8)]
    m64 = lambda x: x % U64
    lo = [w[0] & M52, (w[0] >> 52 | m64(w[1] << 12)) & M52, (w[1] >> 40 | m64(w[2] << 24)) & M52,
          (w[2] >> 28 | m64(w[3] << 36)) & M52, (w[3] >> 16 | m64(w[4] << 48)) & M52]
    hi = [(w[4] >> 4) & M52, (w[4] >> 56 | m64(w[5] << 8)) & M52, (w[5] >> 44 | m64(w[6] << 20)) & M52,
          (w[6] >> 32 | m64(w[7] << 32)) & M52, w[7] >> 20]
    lo = montgomery_reduce(mul_internal(lo, R)); hi = montgomery_reduce(mul_internal(hi, RR))
    return add(hi, lo)
rng = random.Random(231220262)
N = int(sys.argv[1]) if len(sys.argv) > 1 else 20000
bords = [0, 1, LL - 1, LL - 2, 2**252 - 1, 2**252]
for n in range(N):
    A = bords[n] % LL if n < len(bords) else rng.randrange(LL)
    B = bords[-1 - n] % LL if n < len(bords) else rng.randrange(LL)
    a, b = limbs(A), limbs(B)
    if val(add(a, b)) != (A + B) % LL: ecarts += 1
    if val(sub(a, b)) != (A - B) % LL: ecarts += 1
    if val(mul(a, b)) != A * B % LL: ecarts += 1
    if val(square(a)) != A * A % LL: ecarts += 1
    w = bytes(rng.randrange(256) for _ in range(64)) if n >= 2 else (b"\xff" * 64 if n == 0 else bytes(64))
    if val(from_bytes_wide(w)) != int.from_bytes(w, 'little') % LL: ecarts += 1
    s = bytes(rng.randrange(256) for _ in range(32))
    if val(from_bytes(s)) != int.from_bytes(s, 'little') % 2**256: ecarts += 1
    if to_bytes(a) != A.to_bytes(32, 'little'): ecarts += 1
print(f"Scalar52 : {N} tirages (dont 0, 1, l - 1, l - 2, 2^252), constantes vérifiées, aucun débordement ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
