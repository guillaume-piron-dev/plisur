"""Lancer : python -I -X utf8 -B revues/outils/emulation_sha2_autres.py <consts.rs> <sha256/loongarch64_asm.rs> <sha512/loongarch64_asm.rs> [messages, 300 par défaut]
(fichiers de sha2 0.11.3, à prendre dans le registre de Cargo).
Les moteurs de sha2 0.11.3 que Plisur n'emploie pas sur x86, refaits en Python : aarch64 (sha256/aarch64_sha2.rs et
sha512/aarch64_sha3.rs), avec les instructions SHA256H, SHA256H2, SHA256SU0, SHA256SU1, SHA512H, SHA512H2,
SHA512SU0 et SHA512SU1 écrites d'après le pseudo-code du manuel d'Arm (Arm ARM) ; loongarch64 (les deux blocs
d'assembleur, dont les macros sont développées ici comme concat! le fait, puis exécutés par un petit interprète des
instructions qu'ils emploient) ; et la décomposition en moitiés de 32 bits de riscv32 (sha512sum0r et les autres,
d'après la spécification Zknh). Empreintes comparées à hashlib."""
import ast, hashlib, random, re, sys
M32, M64 = 2**32 - 1, 2**64 - 1
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)
texte = open(sys.argv[1], encoding="utf-8").read()
def tab(nom): return [int(x, 16) for x in re.findall(r"0x([0-9a-fA-F_]+)", re.search(rf"(?:const|static) {nom}\b[^=]*=\s*\[([^\]]*)\]", texte).group(1).replace("_", ""))]
RK256, RK512 = tab("SHA256_RK"), tab("SHA512_RK")
H256, H512 = tab("H256_256"), tab("H512_512")
r32 = lambda x, n: ((x >> n) | (x << (32 - n))) & M32
r64 = lambda x, n: ((x >> n) | (x << (64 - n))) & M64
S0_32 = lambda x: r32(x, 2) ^ r32(x, 13) ^ r32(x, 22); S1_32 = lambda x: r32(x, 6) ^ r32(x, 11) ^ r32(x, 25)
s0_32 = lambda x: r32(x, 7) ^ r32(x, 18) ^ (x >> 3); s1_32 = lambda x: r32(x, 17) ^ r32(x, 19) ^ (x >> 10)
S0_64 = lambda x: r64(x, 28) ^ r64(x, 34) ^ r64(x, 39); S1_64 = lambda x: r64(x, 14) ^ r64(x, 18) ^ r64(x, 41)
s0_64 = lambda x: r64(x, 1) ^ r64(x, 8) ^ (x >> 7); s1_64 = lambda x: r64(x, 19) ^ r64(x, 61) ^ (x >> 6)
ch = lambda e, f, g, m: (e & f) ^ (~e & m & g); maj = lambda a, b, c: (a & b) ^ (a & c) ^ (b & c)

# ---------- aarch64 : un vecteur = liste de voies, voie 0 en bas ----------
def sha256hash(X, Y, W, part1):  # Arm ARM, SHA256hash()
    X, Y = list(X), list(Y)
    for e in range(4):
        chs = ch(Y[0], Y[1], Y[2], M32); mj = maj(X[0], X[1], X[2])
        t = (Y[3] + S1_32(Y[0]) + chs + W[e]) & M32
        X[3] = (t + X[3]) & M32
        Y[3] = (t + S0_32(X[0]) + mj) & M32
        Y, X = [X[3]] + Y[:3], [Y[3]] + X[:3]      # ROL(Y:X, 32)
    return X if part1 else Y
def vsha256hq_u32(abcd, efgh, wk): return sha256hash(abcd, efgh, wk, True)       # SHA256H Qd=abcd, Qn=efgh
def vsha256h2q_u32(efgh, abcd, wk): return sha256hash(abcd, efgh, wk, False)     # SHA256H2 : SHA256hash(V[n], V[d], ...)
def vsha256su0q_u32(w0, w4):
    T = w0[1:] + [w4[0]]
    return [(w0[e] + s0_32(T[e])) & M32 for e in range(4)]
def vsha256su1q_u32(tw, w8, w12):
    T0 = w8[1:] + [w12[0]]; T1 = w12[2:]; r = [0] * 4
    for e in range(2): r[e] = (s1_32(T1[e]) + tw[e] + T0[e]) & M32
    T1 = r[:2]
    for e in range(2, 4): r[e] = (s1_32(T1[e - 2]) + tw[e] + T0[e]) & M32
    return r
vaddq = lambda a, b, m: [(x + y) & m for x, y in zip(a, b)]
def arm256(state, blocks):
    abcd, efgh = state[0:4], state[4:8]
    rk = lambda i: RK256[i:i + 4]
    for block in blocks:
        ao, eo = abcd, efgh
        s = [[int.from_bytes(block[16 * i + 4 * j:16 * i + 4 * j + 4], "big") for j in range(4)] for i in range(4)]  # vld1q_u8 + vrev32q_u8
        def quatre(w, t):
            nonlocal abcd, efgh
            tmp = vaddq(w, rk(t), M32); prev = abcd
            abcd = vsha256hq_u32(prev, efgh, tmp); efgh = vsha256h2q_u32(efgh, prev, tmp)
        for i in range(4): quatre(s[i], 4 * i)
        for t in range(16, 64, 16):
            s[0] = vsha256su1q_u32(vsha256su0q_u32(s[0], s[1]), s[2], s[3]); quatre(s[0], t)
            s[1] = vsha256su1q_u32(vsha256su0q_u32(s[1], s[2]), s[3], s[0]); quatre(s[1], t + 4)
            s[2] = vsha256su1q_u32(vsha256su0q_u32(s[2], s[3]), s[0], s[1]); quatre(s[2], t + 8)
            s[3] = vsha256su1q_u32(vsha256su0q_u32(s[3], s[0]), s[1], s[2]); quatre(s[3], t + 12)
        abcd = vaddq(abcd, ao, M32); efgh = vaddq(efgh, eo, M32)
    state[:] = abcd + efgh
def vsha512hq_u64(W, X, Y):  # SHA512H Qd=W, Qn=X, Vm=Y
    hi = ((Y[1] & X[0]) ^ (~Y[1] & M64 & X[1])); hi = (hi + S1_64(Y[1]) + W[1]) & M64
    tmp = (hi + Y[0]) & M64
    lo = ((tmp & Y[1]) ^ (~tmp & M64 & X[0])); lo = (lo + S1_64(tmp) + W[0]) & M64
    return [lo, hi]
def vsha512h2q_u64(W, X, Y):  # SHA512H2 Qd=W, Qn=X, Vm=Y
    hi = (X[0] & Y[1]) ^ (X[0] & Y[0]) ^ (Y[1] & Y[0]); hi = (hi + S0_64(Y[0]) + W[1]) & M64
    lo = (hi & Y[0]) ^ (hi & Y[1]) ^ (Y[1] & Y[0]); lo = (lo + S0_64(hi) + W[0]) & M64
    return [lo, hi]
def vsha512su0q_u64(W, X): return [(W[0] + s0_64(W[1])) & M64, (W[1] + s0_64(X[0])) & M64]
def vsha512su1q_u64(W, X, Y): return [(W[0] + s1_64(X[0]) + Y[0]) & M64, (W[1] + s1_64(X[1]) + Y[1]) & M64]
vext = lambda a, b: [a[1], b[0]]                                 # vextq_u64(a, b, 1)
def arm512(state, blocks):
    ab, cd, ef, gh = state[0:2], state[2:4], state[4:6], state[6:8]
    rk = lambda i: RK512[i:i + 2]
    for block in blocks:
        orig = (ab, cd, ef, gh)
        s = [[int.from_bytes(block[16 * i + 8 * j:16 * i + 8 * j + 8], "big") for j in range(2)] for i in range(8)]  # vrev64q_u8
        def deux(w, t, k):
            nonlocal ab, cd, ef, gh
            ini = vaddq(w, rk(t), M64)
            if k == 0:
                sm = vaddq(vext(ini, ini), gh, M64); it = vsha512hq_u64(sm, vext(ef, gh), vext(cd, ef))
                gh = vsha512h2q_u64(it, cd, ab); cd = vaddq(cd, it, M64)
            elif k == 1:
                sm = vaddq(vext(ini, ini), ef, M64); it = vsha512hq_u64(sm, vext(cd, ef), vext(ab, cd))
                ef = vsha512h2q_u64(it, ab, gh); ab = vaddq(ab, it, M64)
            elif k == 2:
                sm = vaddq(vext(ini, ini), cd, M64); it = vsha512hq_u64(sm, vext(ab, cd), vext(gh, ab))
                cd = vsha512h2q_u64(it, gh, ef); gh = vaddq(gh, it, M64)
            else:
                sm = vaddq(vext(ini, ini), ab, M64); it = vsha512hq_u64(sm, vext(gh, ab), vext(ef, gh))
                ab = vsha512h2q_u64(it, ef, cd); ef = vaddq(ef, it, M64)
        for i in range(8): deux(s[i], 2 * i, i % 4)
        for t in range(16, 80, 16):
            for i in range(8):
                s[i] = vsha512su1q_u64(vsha512su0q_u64(s[i], s[(i + 1) % 8]), s[(i + 7) % 8], vext(s[(i + 4) % 8], s[(i + 5) % 8]))
                deux(s[i], t + 2 * i, i % 4)
        ab, cd, ef, gh = (vaddq(x, y, M64) for x, y in zip((ab, cd, ef, gh), orig))
    state[:] = ab + cd + ef + gh

# ---------- loongarch64 : développement des macros, puis interprète ----------
def developper(chemin):
    src = open(chemin, encoding="utf-8").read()
    src = re.sub(r"//[^\n]*", "", src)
    macros = {}
    for m in re.finditer(r"macro_rules! (\w+) \{\s*\(([^)]*)\) => \{\s*c!\((.*?)\)\s*\};\s*\}", src, re.S):
        params = re.findall(r"\$(\w+):literal", m.group(2)); macros[m.group(1)] = (params, m.group(3))
    def expand(nom, args):
        params, corps = macros[nom]; env = dict(zip(params, args)); out = []
        for tok in re.finditer(r'"((?:[^"\\]|\\.)*)"|\$(\w+)|(\w+)!\(([^)]*)\)', corps):
            if tok.group(1) is not None: out.append(tok.group(1))
            elif tok.group(2): out.append(env[tok.group(2)])
            else:
                sous = [x.strip().strip('"') if not x.strip().startswith("$") else env[x.strip()[1:]] for x in tok.group(4).split(",")]
                out.append(expand(tok.group(3), sous))
        return "".join(out)
    corps = re.search(r"asm!\((.*?)\n\s*in\(\"\$a0\"\)", src, re.S).group(1)
    instr = []
    for tok in re.finditer(r'"((?:[^"\\]|\\.)*)"\s*,|(\w+)!\(([^)]*)\)\s*,', corps):
        if tok.group(1) is not None: instr.append(tok.group(1))
        else: instr.append(expand(tok.group(2), [x.strip().strip('"') for x in tok.group(3).split(",")]))
    return [i.strip() for i in ";".join(instr).split(";") if i.strip()]
def sx32(v): v &= M32; return (v | ~M32) & M64 if v >> 31 else v
OPS = {ast.Add: lambda x, y: x + y, ast.Sub: lambda x, y: x - y, ast.Mult: lambda x, y: x * y, ast.BitAnd: lambda x, y: x & y}
def evaluer(expr):
    """Décalages et adresses de l'assembleur (« 8*4 », « (0x40-1)&0x3f ») : entiers et + - * & seulement, sans eval."""
    if not re.fullmatch(r"[0-9xXa-fA-F()&*+\- ]+", expr): raise ValueError(expr)
    def ev(n):
        if isinstance(n, ast.Constant) and type(n.value) is int: return n.value
        if isinstance(n, ast.BinOp) and type(n.op) in OPS: return OPS[type(n.op)](ev(n.left), ev(n.right))
        if isinstance(n, ast.UnaryOp) and isinstance(n.op, ast.USub): return -ev(n.operand)
        raise ValueError(expr)
    return ev(ast.parse(expr.strip(), mode="eval").body)
def executer(prog, regs, mem):
    labels = {l[:-1]: k for k, l in enumerate(prog) if l.endswith(":")}
    pc, pas = 0, 0
    def adr(base, off): return (regs[base] + evaluer(off)) & M64
    while pc < len(prog):
        ins = prog[pc]; pc += 1; pas += 1
        if ins.endswith(":"): continue
        op, _, reste = ins.partition(" "); a = [x.strip() for x in reste.split(",", 2)]
        if op == "ld.w": regs[a[0]] = sx32(int.from_bytes(mem[adr(a[1], a[2])], "little"))
        elif op == "ld.d": regs[a[0]] = int.from_bytes(mem[adr(a[1], a[2])], "little")
        elif op == "st.w": mem[adr(a[1], a[2])] = (regs[a[0]] & M32).to_bytes(4, "little")
        elif op == "st.d": mem[adr(a[1], a[2])] = regs[a[0]].to_bytes(8, "little")
        elif op == "revb.2h":
            b = (regs[a[1]] & M32).to_bytes(4, "little"); regs[a[0]] = sx32(int.from_bytes(bytes([b[1], b[0], b[3], b[2]]), "little"))
        elif op == "revb.d": regs[a[0]] = int.from_bytes(regs[a[1]].to_bytes(8, "little")[::-1], "little")
        elif op == "rotri.w": regs[a[0]] = sx32(r32(regs[a[1]] & M32, evaluer(a[2])))
        elif op == "rotri.d": regs[a[0]] = r64(regs[a[1]], evaluer(a[2]))
        elif op == "srli.w": regs[a[0]] = sx32((regs[a[1]] & M32) >> evaluer(a[2]))
        elif op == "srli.d": regs[a[0]] = regs[a[1]] >> evaluer(a[2])
        elif op == "add.w": regs[a[0]] = sx32(regs[a[1]] + regs[a[2]])
        elif op == "add.d": regs[a[0]] = (regs[a[1]] + regs[a[2]]) & M64
        elif op == "addi.d": regs[a[0]] = (regs[a[1]] + evaluer(a[2])) & M64
        elif op == "xor": regs[a[0]] = regs[a[1]] ^ regs[a[2]]
        elif op == "and": regs[a[0]] = regs[a[1]] & regs[a[2]]
        elif op == "or": regs[a[0]] = regs[a[1]] | regs[a[2]]
        elif op == "bnez":
            if regs[a[0]]: pc = labels[a[1][:-1]]
        else: raise ValueError(f"instruction non prise en charge : {ins}")
def la_compress(prog, W, state, blocks, RK):
    if not blocks: return
    zones = [(0x10000, bytearray(b"".join(v.to_bytes(W, "little") for v in state))), (0x20000, bytearray(b"".join(blocks))),
             (0x30000, bytearray(b"".join(v.to_bytes(W, "little") for v in RK))), (0x80000 - 16 * W, bytearray(16 * W))]
    class Mem:
        def __getitem__(self, ad):
            n = W_lu[0]
            for base, buf in zones:
                if base <= ad and ad + n <= base + len(buf): return bytes(buf[ad - base:ad - base + n])
            raise IndexError(f"lecture hors des zones : {ad:#x}")
        def __setitem__(self, ad, v):
            for base, buf in zones:
                if base <= ad and ad + len(v) <= base + len(buf): buf[ad - base:ad - base + len(v)] = v; return
            raise IndexError(f"écriture hors des zones : {ad:#x}")
    W_lu = [W]
    regs = {f"${r}": 0 for r in ["a0", "a1", "a2", "a3", "a4", "a5", "a6", "a7", "t0", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "sp"]}
    regs.update({"$a0": 0x10000, "$a1": 0x20000, "$a2": len(blocks), "$a3": 0x30000, "$sp": 0x80000})
    executer(prog, regs, Mem())
    if regs["$sp"] != 0x80000: ecart("loongarch64 : la pile n'est pas rendue")
    st = zones[0][1]; state[:] = [int.from_bytes(st[W * i:W * i + W], "little") for i in range(8)]
PROG256, PROG512 = developper(sys.argv[2]), developper(sys.argv[3])
for p, n in ((PROG256, 64), (PROG512, 80)):
    if sum(1 for i in p if i.startswith("st.") and "$sp" in i) != n: ecart("loongarch64 : nombre de tours développés")

# ---------- riscv32 : moitiés de 32 bits (Zknh) ----------
sl = lambda x, n: (x << n) & M32
def sha512sum0r(r1, r2): return sl(r1, 25) ^ sl(r1, 30) ^ (r1 >> 28) ^ (r2 >> 7) ^ (r2 >> 2) ^ sl(r2, 4)
def sha512sum1r(r1, r2): return sl(r1, 23) ^ (r1 >> 14) ^ (r1 >> 18) ^ (r2 >> 9) ^ sl(r2, 18) ^ sl(r2, 14)
def sha512sig0l(r1, r2): return (r1 >> 1) ^ (r1 >> 7) ^ (r1 >> 8) ^ sl(r2, 31) ^ sl(r2, 25) ^ sl(r2, 24)
def sha512sig0h(r1, r2): return (r1 >> 1) ^ (r1 >> 7) ^ (r1 >> 8) ^ sl(r2, 31) ^ sl(r2, 24)
def sha512sig1l(r1, r2): return sl(r1, 3) ^ (r1 >> 6) ^ (r1 >> 19) ^ (r2 >> 29) ^ sl(r2, 26) ^ sl(r2, 13)
def sha512sig1h(r1, r2): return sl(r1, 3) ^ (r1 >> 6) ^ (r1 >> 19) ^ (r2 >> 29) ^ sl(r2, 13)
def deux_moities(fh, fl, x): hi, lo = x >> 32, x & M32; return (fh(hi, lo) << 32) | fl(lo, hi)
rng = random.Random(23122026)
for _ in range(20000):
    x = rng.getrandbits(64)
    if deux_moities(sha512sum0r, sha512sum0r, x) != S0_64(x): ecart("riscv32 sha512sum0"); break
    if deux_moities(sha512sum1r, sha512sum1r, x) != S1_64(x): ecart("riscv32 sha512sum1"); break
    if deux_moities(sha512sig0h, sha512sig0l, x) != s0_64(x): ecart("riscv32 sha512sig0"); break
    if deux_moities(sha512sig1h, sha512sig1l, x) != s1_64(x): ecart("riscv32 sha512sig1"); break
    w, k = rng.getrandbits(64), rng.getrandbits(64)                    # add_rk de riscv32 : addition avec retenue
    wl, wh, kl, kh = w & M32, w >> 32, k & M32, k >> 32
    wl = (wl + kl) & M32; c = int(wl < kl); wh = (wh + kh + c) & M32
    if (wh << 32) | wl != (w + k) & M64: ecart("riscv32 add_rk"); break

# ---------- comparaison ----------
def hacher(msg, bs, W, iv, comp):
    L = len(msg) * 8; pad = msg + b"\x80" + bytes((-(len(msg) + 1 + 2 * W)) % bs) + L.to_bytes(2 * W, "big")
    st = list(iv); comp(st, [pad[i:i + bs] for i in range(0, len(pad), bs)])
    return b"".join(v.to_bytes(W, "big") for v in st)
N = int(sys.argv[4]) if len(sys.argv) > 4 else 300
longueurs = sorted({0, 1, 55, 56, 63, 64, 65, 111, 112, 127, 128, 129, 255, 256, 257})
for n in range(N):
    L = longueurs[n] if n < len(longueurs) else rng.randrange(0, 700)
    msg = rng.randbytes(L); a256, a512 = hashlib.sha256(msg).digest(), hashlib.sha512(msg).digest()
    if hacher(msg, 64, 4, H256, arm256) != a256: ecart(f"aarch64 sha256, {L} octets")
    if hacher(msg, 128, 8, H512, arm512) != a512: ecart(f"aarch64 sha512, {L} octets")
    if n < N // 3 or n < len(longueurs):
        if hacher(msg, 64, 4, H256, lambda s, b: la_compress(PROG256, 4, s, b, RK256)) != a256: ecart(f"loongarch64 sha256, {L} octets")
        if hacher(msg, 128, 8, H512, lambda s, b: la_compress(PROG512, 8, s, b, RK512)) != a512: ecart(f"loongarch64 sha512, {L} octets")
    if ecarts > 5: break
print(f"sha2 (aarch64, loongarch64, riscv32) : {N} messages contre hashlib (aarch64), {max(N // 3, len(longueurs))} (loongarch64, "
      f"{len(PROG256)} et {len(PROG512)} instructions développées) ; moitiés de riscv32 sur 20 000 tirages ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
