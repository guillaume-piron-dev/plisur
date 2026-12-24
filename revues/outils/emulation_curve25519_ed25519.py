"""Lancer : python -I -X utf8 -B revues/outils/emulation_curve25519_ed25519.py <constants.rs> [tirages, 200 par défaut]
(<constants.rs> : backend/serial/u64/constants.rs de curve25519-dalek 5.1.0, à prendre dans le registre de Cargo).
La vérification stricte d'Ed25519 sur le moteur série (ed25519-dalek 3.0.0 verify_strict ; curve25519-dalek 5.1.0 :
décompression et sqrt_ratio_i, curve_models, NafLookupTable5, table AFFINE_ODD_MULTIPLES_OF_BASEPOINT,
non_adjacent_form, vartime_double_base, compression) refaite pas à pas, modulo p (le champ lui-même est refait à part :
emulation_curve25519_champ.py), et comparée à une implémentation de référence de la RFC 8032 écrite ici, ancrée sur
les vecteurs de la RFC (TEST 1, § 7.1, et Ed25519ph, § 7.3, copié des tests d'ed25519-dalek)."""
import hashlib, random, re, sys
P = 2**255 - 19
L = 2**252 + 27742317777372353535851937790883648493
def inv(x): return pow(x, P - 2, P)
D = -121665 * inv(121666) % P
I = pow(2, (P - 1) // 4, P)  # racine carrée de -1
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)

# ---------- constantes de la crate, lues dans constants.rs et vérifiées ----------
texte = open(sys.argv[1], encoding="utf-8").read()
def bloc(nom):
    i = texte.index(f"const {nom}:")
    fin = texte.find("\npub", i + 1)
    return texte[i:fin if fin > 0 else len(texte)]
def limbes(b): return [sum(int(x) << (51 * k) for k, x in enumerate(re.findall(r"\d+", m))) for m in re.findall(r"from_limbs\(\[([^\]]*)\]", b)]
EDWARDS_D, = limbes(bloc("EDWARDS_D"))
EDWARDS_D2, = limbes(bloc("EDWARDS_D2"))
SQRT_M1, = limbes(bloc("SQRT_M1"))
BX, BY, BZ, BT = limbes(bloc("ED25519_BASEPOINT_POINT"))
TABLE_B = limbes(bloc("AFFINE_ODD_MULTIPLES_OF_BASEPOINT"))
if EDWARDS_D % P != D: ecart("EDWARDS_D")
if EDWARDS_D2 % P != 2 * D % P: ecart("EDWARDS_D2")
if SQRT_M1 % P not in (I, P - I) or SQRT_M1 * SQRT_M1 % P != P - 1: ecart("SQRT_M1")
if BY % P != 4 * inv(5) % P or BZ != 1 or BT % P != BX * BY % P: ecart("point de base")
if len(TABLE_B) != 64 * 3: ecart(f"table de la base : {len(TABLE_B)} éléments")

# ---------- référence, RFC 8032 § 5.1, écrite indépendamment ----------
def r_add(p, q):
    x1, y1 = p; x2, y2 = q
    t = D * x1 * x2 * y1 * y2 % P
    return ((x1 * y2 + x2 * y1) * inv(1 + t) % P, (y1 * y2 + x1 * x2) * inv(1 - t) % P)
def r_mul(k, p):
    r = (0, 1)
    while k:
        if k & 1: r = r_add(r, p)
        p = r_add(p, p); k >>= 1
    return r
def r_enc(p):
    x, y = p; return (y | ((x & 1) << 255)).to_bytes(32, "little")
def r_dec(b):
    v = int.from_bytes(b, "little"); y = v & (2**255 - 1); s = v >> 255
    if y >= P: return None
    x2 = (y * y - 1) * inv(D * y * y + 1) % P
    x = pow(x2, (P + 3) // 8, P)
    if (x * x - x2) % P: x = x * I % P
    if (x * x - x2) % P: return None
    if x == 0 and s: return None
    if x & 1 != s: x = P - x
    return (x, y)
B = r_dec((4 * inv(5) % P).to_bytes(32, "little"))
def sha512(*m): return hashlib.sha512(b"".join(m)).digest()
def r_cle(sec):
    h = sha512(sec); a = int.from_bytes(h[:32], "little")
    a &= (1 << 254) - 8; a |= 1 << 254
    return a, h[32:], r_enc(r_mul(a, B))
def r_signer(sec, msg, dom=b""):
    a, prefixe, A = r_cle(sec)
    r = int.from_bytes(sha512(dom, prefixe, msg), "little") % L
    R = r_enc(r_mul(r, B))
    k = int.from_bytes(sha512(dom, R, A, msg), "little") % L
    return R + ((r + k * a) % L).to_bytes(32, "little")
if (B[0] - BX) % P: ecart("abscisse du point de base")

# ancres : RFC 8032, TEST 1 (§ 7.1) et Ed25519ph (§ 7.3)
sec1 = bytes.fromhex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
if r_cle(sec1)[2].hex() != "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a": ecart("RFC 8032 TEST 1, clé")
if r_signer(sec1, b"").hex() != ("e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"):
    ecart("RFC 8032 TEST 1, signature")
sec_ph = bytes.fromhex("833fe62409237b9d62ec77587520911e9a759cec1d19755b7da901b96dca3d42")
dom_ph = b"SigEd25519 no Ed25519 collisions" + bytes([1, 0])
if r_cle(sec_ph)[2].hex() != "ec172b93ad5e563bf4932c70e1245034c35467ef2efd4d64ebf819683467e2bf": ecart("RFC 8032 § 7.3, clé")
if r_signer(sec_ph, sha512(b"abc"), dom_ph).hex() != ("98a70222f0b8121aa9d30f813d683f809e462b469c7ff87639499bb94e6dae4131f85042463c2a355a2003d062adf5aaa10b8c61e636062aaad11c2a26083406"):
    ecart("RFC 8032 § 7.3, signature")

# ---------- la crate, pas à pas (coordonnées étendues X, Y, Z, T ; valeurs modulo p) ----------
def is_negative(x): return (x % P) & 1
def sqrt_ratio_i(u, v):
    v3 = v * v % P * v % P; v7 = v3 * v3 % P * v % P
    r = u * v3 % P * pow(u * v7 % P, (P - 5) // 8, P) % P
    check = v * r * r % P
    correct = check == u % P; flipped = check == (-u) % P; flipped_i = check == (-u) * SQRT_M1 % P
    if flipped or flipped_i: r = SQRT_M1 * r % P
    if is_negative(r): r = (-r) % P
    return (correct or flipped), r
def decompress(b):
    y = int.from_bytes(b, "little") & (2**255 - 1)   # FieldElement::from_bytes ignore le bit de poids fort
    ok, x = sqrt_ratio_i(y * y - 1, y * y % P * EDWARDS_D + 1)
    if not ok: return None
    if b[31] >> 7: x = (-x) % P
    return (x, y % P, 1, x * y % P)
def proj_double(p):
    X, Y, Z = p
    XX, YY, ZZ2 = X * X, Y * Y, 2 * Z * Z
    s = (X + Y) ** 2
    return ((s - (YY + XX)) % P, (YY + XX) % P, (YY - XX) % P, (ZZ2 - (YY - XX)) % P)  # CompletedPoint
def comp_proj(c): X, Y, Z, T = c; return (X * T % P, Y * Z % P, Z * T % P)
def comp_ext(c): X, Y, Z, T = c; return (X * T % P, Y * Z % P, Z * T % P, X * Y % P)
def proj_ext(p): X, Y, Z = p; return (X * Z % P, Y * Z % P, Z * Z % P, X * Y % P)
def ext_proj(e): return e[:3]
def niels(e): X, Y, Z, T = e; return ((Y + X) % P, (Y - X) % P, Z, T * EDWARDS_D2 % P)
def add_niels(e, n, signe):
    X, Y, Z, T = e; ypx, ymx, nz, t2d = n
    if signe < 0: ypx, ymx, t2d = ymx, ypx, -t2d
    PP = (Y + X) * ypx; MM = (Y - X) * ymx; TT = T * t2d; ZZ2 = 2 * Z * nz
    return ((PP - MM) % P, (PP + MM) % P, (ZZ2 + TT) % P, (ZZ2 - TT) % P)
def add_affine_niels(e, n, signe):
    X, Y, Z, T = e; ypx, ymx, xy2d = n
    if signe < 0: ypx, ymx, xy2d = ymx, ypx, -xy2d
    PP = (Y + X) * ypx; MM = (Y - X) * ymx; TT = T * xy2d; Z2 = 2 * Z
    return ((PP - MM) % P, (PP + MM) % P, (Z2 + TT) % P, (Z2 - TT) % P)
def ext_double(e): return comp_ext(proj_double(ext_proj(e)))
def table5(A):
    t = [niels(A)]; A2 = ext_double(A)
    for i in range(7): t.append(niels(comp_ext(add_niels(A2, t[i], 1))))
    return t
def naf(s, w):
    x = int.from_bytes(s, "little"); out = [0] * 256; pos = 0; carry = 0; width = 1 << w
    while pos < 256:
        window = carry + ((x >> pos) & (width - 1))
        if window & 1 == 0: pos += 1; continue
        if window < width // 2: carry = 0; out[pos] = window
        else: carry = 1; out[pos] = window - width
        pos += w
    return out
def vartime_double_base(a, A, b):
    an, bn = naf(a, 5), naf(b, 8)
    i = 255
    for j in range(255, -1, -1):
        i = j
        if an[i] or bn[i]: break
    tA = table5(A)
    tB = [tuple(TABLE_B[3 * k:3 * k + 3]) for k in range(64)]
    r = (0, 1, 1)
    while True:
        t = proj_double(r)
        if an[i]: t = add_niels(comp_ext(t), tA[abs(an[i]) // 2], an[i])
        if bn[i]: t = add_affine_niels(comp_ext(t), tB[abs(bn[i]) // 2], bn[i])
        r = comp_proj(t)
        if i == 0: break
        i -= 1
    return proj_ext(r)
def compress(e):
    X, Y, Z, _ = e; z = inv(Z); x, y = X * z % P, Y * z % P
    return (y | (is_negative(x) << 255)).to_bytes(32, "little")
def is_small_order(e):
    p = ext_proj(e)
    for _ in range(2): p = comp_proj(proj_double(p))
    X, Y, Z, _ = comp_ext(proj_double(p))
    return X % P == 0 and (Y - Z) % P == 0
def neg(e): X, Y, Z, T = e; return ((-X) % P, Y, Z, (-T) % P)
def verify_strict(A_bytes, msg, sig, dom=b""):
    A = decompress(A_bytes)               # VerifyingKey::from_bytes
    if A is None or len(sig) != 64: return False
    R_bytes, s_bytes = sig[:32], sig[32:]
    s = int.from_bytes(s_bytes, "little")
    if s >= L: return False               # Scalar::from_canonical_bytes
    R = decompress(R_bytes)
    if R is None or is_small_order(R) or is_small_order(A): return False
    k = int.from_bytes(sha512(dom, R_bytes, A_bytes, msg), "little") % L
    return compress(vartime_double_base(k.to_bytes(32, "little"), neg(A), s_bytes)) == R_bytes

# la table de la base, contre la référence : impairs 1B à 127B, en (y + x, y - x, 2dxy)
for k in range(64):
    x, y = r_mul(2 * k + 1, B)
    ypx, ymx, xy2d = TABLE_B[3 * k:3 * k + 3]
    if (ypx - (y + x)) % P or (ymx - (y - x)) % P or (xy2d - 2 * D * x * y) % P: ecart(f"table de la base, {2 * k + 1}B")
# vecteurs, puis tirages : signature de la référence, vérification par la crate
pub1 = r_cle(sec1)[2]; sig1 = r_signer(sec1, b"")
if not verify_strict(pub1, b"", sig1): ecart("TEST 1 refusé")
pub_ph = r_cle(sec_ph)[2]
if not verify_strict(pub_ph, sha512(b"abc"), r_signer(sec_ph, sha512(b"abc"), dom_ph), dom_ph): ecart("§ 7.3 refusé")
rng = random.Random(231220263)
N = int(sys.argv[2]) if len(sys.argv) > 2 else 200
for n in range(N):
    sec = bytes(rng.randrange(256) for _ in range(32)); msg = bytes(rng.randrange(256) for _ in range(rng.randrange(0, 200)))
    pub = r_cle(sec)[2]; sig = r_signer(sec, msg)
    if not verify_strict(pub, msg, sig): ecart(f"signature juste refusée ({n})")
    faux = bytearray(sig); faux[rng.randrange(64)] ^= 1 << rng.randrange(8)
    if verify_strict(pub, msg, bytes(faux)): ecart(f"signature retouchée acceptée ({n})")
    if verify_strict(pub, msg + b"x", sig): ecart(f"message changé accepté ({n})")
    s = int.from_bytes(sig[32:], "little") + L      # s non canonique (malléabilité)
    if s < 2**256 and verify_strict(pub, msg, sig[:32] + s.to_bytes(32, "little")): ecart(f"s + l accepté ({n})")
    # le produit lui-même, contre la référence, pour des scalaires et un point quelconques
    a, b = rng.randrange(L), rng.randrange(L); Ap = r_mul(rng.randrange(1, L), B)
    e = vartime_double_base(a.to_bytes(32, "little"), (Ap[0], Ap[1], 1, Ap[0] * Ap[1] % P), b.to_bytes(32, "little"))
    if compress(e) != r_enc(r_add(r_mul(a, Ap), r_mul(b, B))): ecart(f"vartime_double_base ({n})")
# petit ordre : l'identité comme R ou comme clé est refusée
ident = (1).to_bytes(32, "little")
if verify_strict(ident, b"m", ident + bytes(32)): ecart("clé d'ordre 1 acceptée")
if verify_strict(pub1, b"", ident + sig1[32:]): ecart("R d'ordre 1 accepté")
print(f"Ed25519 (vérification stricte, moteur série) : constantes et table de la base vérifiées ; 2 vecteurs de la RFC 8032 ; "
      f"{N} tirages (signature juste, retouchée, message changé, s + l, produit contre la référence) ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
