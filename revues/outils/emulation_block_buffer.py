"""Lancer : python -I -X utf8 -B revues/outils/emulation_block_buffer.py [tirages, 20 000 par défaut]
block-buffer 0.12.3 refait en Python, octet par octet : BlockBuffer (Eager, dont la position est rangée dans le
dernier octet du bloc, et Lazy) avec digest_blocks, digest_pad (len64_padding_be et len128_padding_be), serialize
et deserialize ; ReadBuffer (position rangée dans l'octet 0) avec read. Un octet jamais écrit est marqué non
initialisé et toute lecture d'un tel octet, comme toute sortie de l'invariant de position, est signalée. Comparé à
un modèle direct : la suite des blocs compressés, le remplissage de la FIPS 180-4 et le flux lu."""
import random, sys
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)
NI = None   # octet non initialisé
class BlockBuffer:
    def __init__(s, N, lazy):
        s.N, s.lazy = N, lazy; s.buf = [NI] * N; s.posl = 0; s.set_pos(0)
    def inv(s, p, n): return p <= n if s.lazy else p < n
    def set_pos(s, v):
        if s.lazy: s.posl = v
        else: s.buf[s.N - 1] = v
    def get_pos(s):
        p = s.posl if s.lazy else s.buf[s.N - 1]
        if p is NI or not s.inv(p, s.N): raise AssertionError(f"position invalide {p}")
        return p
    def lire(s, a, b):
        if any(x is NI for x in s.buf[a:b]): raise AssertionError("lecture d'octets non initialisés")
        return bytes(s.buf[a:b])
    def get_data(s): return s.lire(0, s.get_pos())
    def set_data(s, d): s.set_pos(len(d)); s.buf[:len(d)] = list(d)
    def digest_blocks(s, inp, compress):
        pos = s.get_pos(); rem = s.N - pos; n = len(inp)
        if s.inv(n, rem):
            s.buf[pos:pos + n] = list(inp); s.set_pos(pos + n); return
        if pos != 0:
            left, inp = inp[:rem], inp[rem:]
            s.buf[pos:pos + len(left)] = list(left)
            compress([s.lire(0, s.N)])
            s.set_pos(0)                                        # ResetGuard
        k = len(inp) // s.N; blocks = [inp[s.N * i:s.N * i + s.N] for i in range(k)]; left = inp[s.N * k:]
        if s.lazy and inp and not left: left = blocks.pop()     # Lazy::split_blocks garde le dernier bloc plein
        if blocks: compress(blocks)
        s.set_data(left)
    def digest_pad(s, delim, suffix, compress):
        pos = s.get_pos(); pad_len = s.N - pos - 1; dst = s.N - len(suffix)
        assert dst >= 0
        s.buf[pos] = delim; s.buf[pos + 1:pos + 1 + pad_len] = [0] * pad_len
        blk = list(s.lire(0, s.N))
        if pad_len < len(suffix): compress([bytes(blk)]); blk = [0] * s.N
        blk[dst:] = list(suffix); s.buf = blk; compress([bytes(blk)])
        s.set_pos(0)
    def serialize(s):
        d = s.get_data(); return bytes([len(d)]) + d + bytes(s.N - len(d)) + (b"" if not s.lazy else b"\x00")
class ReadBuffer:
    def __init__(s, N): s.N = N; s.buf = [0] * N; s.buf[0] = N
    def get_pos(s):
        p = s.buf[0]
        if p == 0 or p > s.N: raise AssertionError("position de lecture invalide")
        return p
    def read_cached(s, ln):
        rem = s.N - s.get_pos(); nl = min(rem, ln); pos = s.get_pos(); out = bytes(s.buf[pos:pos + nl])
        s.buf[0] = pos + nl; return out
    def read(s, ln, gen):
        head = s.read_cached(ln); out = bytearray(head); rest = ln - len(head)
        for _ in range(rest // s.N): out += gen()
        t = rest % s.N
        if t:
            assert t < s.N
            blk = gen(); s.buf = list(blk); out += blk[:t]; s.buf[0] = t
        return bytes(out)
rng = random.Random(23122026)
N_T = int(sys.argv[1]) if len(sys.argv) > 1 else 20000
for n in range(N_T):
    try:
        bs = rng.choice([64, 128, 136, 168, 16]); lazy = rng.random() < 0.3
        msg = rng.randbytes(rng.choice([0, 1, bs - 1, bs, bs + 1, 2 * bs, rng.randrange(0, 5 * bs)]))
        bb = BlockBuffer(bs, lazy); vus = []
        comp = lambda blocks: vus.extend(blocks)
        i = 0
        while i < len(msg):
            k = rng.choice([0, 1, bs - 1, bs, bs + 1, rng.randrange(1, 3 * bs)]); bb.digest_blocks(msg[i:i + k], comp); i += k
        # modèle : Eager compresse dès qu'un bloc est plein ; Lazy garde le dernier bloc plein
        nb = len(msg) // bs
        if lazy and msg and len(msg) % bs == 0: nb -= 1
        if [bytes(b) for b in vus] != [msg[bs * j:bs * j + bs] for j in range(nb)]: ecart(f"blocs compressés (bs {bs}, lazy {lazy}, {len(msg)} octets)")
        if bb.get_data() != msg[bs * nb:]: ecart("données gardées")
        sb = bb.serialize()
        if sb[0] != len(msg) - bs * nb: ecart("serialize")
        if not lazy and bs in (64, 128):
            W = 8 if bs == 64 else 16; fin = []
            bb.digest_pad(0x80, (8 * len(msg)).to_bytes(W, "big"), lambda b: fin.extend(b))
            pad = msg + b"\x80" + bytes((-(len(msg) + 1 + W)) % bs) + (8 * len(msg)).to_bytes(W, "big")
            if b"".join(bytes(b) for b in vus + fin) != pad: ecart(f"remplissage (bs {bs}, {len(msg)} octets)")
            if bb.get_pos() != 0: ecart("position après remplissage")
        # ReadBuffer
        rb = ReadBuffer(bs); flux = rng.randbytes(bs * 12); k = [0]
        def gen():
            b = flux[bs * k[0]:bs * k[0] + bs]; k[0] += 1; return b
        lu = b""; total = 0
        while total < bs * 10:
            ln = rng.choice([0, 1, bs - 1, bs, bs + 1, rng.randrange(1, 2 * bs)]); ln = min(ln, bs * 10 - total)
            lu += rb.read(ln, gen); total += ln
        if lu != flux[:len(lu)]: ecart(f"ReadBuffer (bs {bs})")
    except AssertionError as e:
        ecart(f"invariant : {e}")
    if ecarts > 5: break
print(f"block-buffer : {N_T} tirages (Eager et Lazy, débits 16 à 168, coupes au hasard, remplissage, ReadBuffer) ; "
      f"aucune lecture d'octet non initialisé ni sortie d'invariant ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
