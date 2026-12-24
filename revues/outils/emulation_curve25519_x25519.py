"""Lancer : python -I -X utf8 -B revues/outils/emulation_curve25519_x25519.py (une minute environ).
curve25519-dalek 5.1.0 : l'échelle de Montgomery de X25519 (montgomery.rs : mul_clamped, mul_bits_be,
differential_add_and_double, as_affine) refaite pas à pas sur FieldElement51 émulé (emulation_curve25519_champ.py),
comparée aux vecteurs de la RFC 7748 (§ 5.2 et § 6.1, copiés des tests de x25519-dalek 3.0.0) et à l'itération
de la § 5.2 (1 et 1 000 tours)."""
import os, sys
import importlib.util
spec = importlib.util.spec_from_file_location("champ", os.path.join(os.path.dirname(os.path.abspath(__file__)), "emulation_curve25519_champ.py"))
F = importlib.util.module_from_spec(spec)
import contextlib, io
_argv = sys.argv; sys.argv = [sys.argv[0], "0"]  # le module se lance sans tirage : on ne garde que ses fonctions
try:
    with contextlib.redirect_stdout(io.StringIO()):
        spec.loader.exec_module(F)
except SystemExit:
    pass
sys.argv = _argv
ONE, ZERO = [1, 0, 0, 0, 0], [0] * 5
A24 = [121666, 0, 0, 0, 0]  # APLUS2_OVER_FOUR = (486662 + 2) / 4
def clamp(b):
    b = bytearray(b); b[0] &= 0b11111000; b[31] &= 0b01111111; b[31] |= 0b01000000; return bytes(b)
def cswap(a, b, c):  # conditional_swap, limbe par limbe
    return (b, a) if c else (a, b)
def dad(P, Q, u):
    t0 = F.add(P[0], P[1]); t1 = F.sub(P[0], P[1]); t2 = F.add(Q[0], Q[1]); t3 = F.sub(Q[0], Q[1])
    t4 = F.square(t0); t5 = F.square(t1); t6 = F.sub(t4, t5)
    t7 = F.mul(t0, t3); t8 = F.mul(t1, t2); t9 = F.add(t7, t8); t10 = F.sub(t7, t8)
    t11 = F.square(t9); t12 = F.square(t10); t13 = F.mul(A24, t6); t14 = F.mul(t4, t5)
    t15 = F.add(t13, t5); t16 = F.mul(t6, t15); t17 = F.mul(u, t12); t18 = t11
    return (t14, t16), (t18, t17)
def inverse(w):  # W^(p - 2) par carrés et produits émulés (la crate passe par une chaîne d'additions fixe)
    r = ONE[:]
    for bit in bin(F.P - 2)[2:]:
        r = F.square(r)
        if bit == '1': r = F.mul(r, w)
    return r
def x25519(k, u):
    s = clamp(k)
    bits = [(s[i // 8] >> (i % 8)) & 1 for i in range(256)][::-1][1:]  # bits_le().rev().skip(1)
    au = F.from_bytes(u)
    x0, x1 = (ONE[:], ZERO[:]), (au, ONE[:])
    prev = 0
    for b in bits:
        x0, x1 = cswap(x0, x1, prev ^ b)
        x0, x1 = dad(x0, x1, au)
        prev = b
    x0, x1 = cswap(x0, x1, prev)
    return F.to_bytes(F.mul(x0[0], inverse(x0[1])))
def h(s): return bytes.fromhex(s.replace(" ", ""))
ecarts = 0
vecteurs = [
    ("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4", "e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c",
     "c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552"),
    ("4b66e9d4d1b4673c5ad22691957d6af5c11b6421e0ea01d42ca4169e7918ba0d", "e5210f12786811d3f4b7959d0538ae2c31dbe7106fc03c3efc4cd549c715a493",
     "95cbde9476e8907d7aade45cb4b873f88b595a68799fa152e6f8f7647aac7957"),
]
base = (9).to_bytes(32, 'little')
alice, bob = h("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a"), h("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb")
vecteurs += [(alice.hex(), base.hex(), "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"),
             (bob.hex(), base.hex(), "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"),
             (alice.hex(), "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f", "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742")]
for k, u, attendu in vecteurs:
    if x25519(h(k), h(u)).hex() != attendu: ecarts += 1
# § 5.2, itérations : k = u = 9 ; après 1 tour, puis après 1 000
k = u = base
for i in range(1, 1001):
    k, u = x25519(k, u), k
    if i == 1 and k.hex() != "422c8e7a6227d7bca1350b3e2bb7279f7897b87bb6854b783c60e80311ae3079": ecarts += 1
if k.hex() != "684cf59ba83309552800ef566f2f4d3c1c3887c49360e3875f2eb94d99532c51": ecarts += 1
print(f"X25519 : {len(vecteurs)} vecteurs de la RFC 7748 et 1 000 itérations, aucun débordement ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
