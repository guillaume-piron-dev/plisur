# « De la V1 au gardien » : le gardien adulte de Plisur modelé pas à pas dans Blender 5.0, piloté par ce script.
# Images 1 à 720 : l'atelier (Workbench, rendu « vue de travail ») : le médaillon, l'arche en trou de serrure, la cape
# qui passe du cylindre à la silhouette puis aux plis, la capuche, le visage dans l'ombre, le fermoir, les collines,
# la lune, la constellation. Images 721 à 840 : le même modèle en rendu final (Cycles, carte graphique).
#
#   blender --background --factory-startup --python redesign_blender.py -- --essai 100,300,700
#   blender --background --factory-startup --python redesign_blender.py -- --essai-final 800
#   blender --background --factory-startup --python redesign_blender.py -- --atelier 1 720
#   blender --background --factory-startup --python redesign_blender.py -- --final 721 840 [--echantillons 64]
#
# Les images sortent en PNG dans %TEMP%\plisur_redesign (ou PLISUR_SORTIE) : a_####.png (atelier), f_####.png (final).
import bmesh
import bpy
import math
import os
import sys

ARGS = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
SORTIE = os.environ.get("PLISUR_SORTIE", os.path.join(os.environ.get("TEMP", "/tmp"), "plisur_redesign"))
os.makedirs(SORTIE, exist_ok=True)


def arg(nom, defaut=None):
    return ARGS[ARGS.index(nom) + 1] if nom in ARGS else defaut


def hexa(h, a=1.0):
    h = h.lstrip("#")
    lin = lambda c: c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return tuple(lin(int(h[i:i + 2], 16) / 255) for i in (0, 2, 4)) + (a,)


def noeuds(m):
    try:
        m.use_nodes = True
    except AttributeError:
        pass
    return m.node_tree


def matiere(nom, couleur, rugosite=0.6, metal=0.0, sheen=0.0, emission=None, force=0.0, atelier=None):
    m = bpy.data.materials.new(nom)
    p = next(n for n in noeuds(m).nodes if n.type == "BSDF_PRINCIPLED")
    p.inputs["Base Color"].default_value = hexa(couleur)
    p.inputs["Roughness"].default_value = rugosite
    p.inputs["Metallic"].default_value = metal
    p.inputs["Sheen Weight"].default_value = sheen
    if emission:
        p.inputs["Emission Color"].default_value = hexa(emission)
        p.inputs["Emission Strength"].default_value = force
    m.diffuse_color = hexa(atelier or couleur)  # couleur de la vue de travail (Workbench)
    return m, p


def lier(o, mat, lisse=0):
    o.data.materials.clear()
    o.data.materials.append(mat)
    if hasattr(o.data, "polygons"):
        for f in o.data.polygons:
            f.use_smooth = True
    if lisse:
        s = o.modifiers.new("lisse", "SUBSURF")
        s.levels = s.render_levels = lisse
    return o


def objet(nom, bm, mat, lisse=0):
    me = bpy.data.meshes.new(nom)
    bm.to_mesh(me)
    bm.free()
    o = bpy.data.objects.new(nom, me)
    bpy.context.collection.objects.link(o)
    return lier(o, mat, lisse)


def plaque(nom, contour, y, epaisseur, mat):
    """Forme plate dans le plan XZ (contour [(x, z), ...]), extrudée vers +Y."""
    bm = bmesh.new()
    zmin = min(z for _, z in contour)
    vs = [bm.verts.new((x, y, z - zmin)) for x, z in contour]
    f = bm.faces.new(vs)
    r = bmesh.ops.extrude_face_region(bm, geom=[f])
    bmesh.ops.translate(bm, vec=(0, epaisseur, 0), verts=[v for v in r["geom"] if isinstance(v, bmesh.types.BMVert)])
    bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
    o = objet(nom, bm, mat)
    o.location.z = zmin
    return o


def trou_de_serrure(cx, cz, r, haut_demi, bas_demi, bas_z, n=64):
    """Contour d'un trou de serrure : un cercle (centre cx, cz ; rayon r) prolongé par un trapèze jusqu'à bas_z."""
    a0 = math.asin(min(0.999, haut_demi / r))
    pts = []
    for i in range(n + 1):
        a = -math.pi / 2 + a0 + (2 * math.pi - 2 * a0) * i / n
        pts.append((cx + r * math.cos(a), cz + r * math.sin(a)))
    pts += [(cx - bas_demi, bas_z), (cx + bas_demi, bas_z)]
    return pts


def cle(chemin, valeurs):
    """Clés d'animation : valeurs = [(image, valeur), ...]."""
    for f, v in valeurs:
        o, attr = chemin
        setattr(o, attr, v)
        o.keyframe_insert(attr, frame=f)


def apparaitre(o, debut, fin, axe=None):
    o.hide_render = True
    o.keyframe_insert("hide_render", frame=1)
    o.hide_render = False
    o.keyframe_insert("hide_render", frame=debut)
    s = tuple(o.scale)
    o.scale = (0, 0, 0) if axe is None else tuple(0 if i == axe else s[i] for i in range(3))
    o.keyframe_insert("scale", frame=debut)
    o.scale = s
    o.keyframe_insert("scale", frame=fin)


# --- Scène -----------------------------------------------------------------------------------------------------
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.frame_start, sc.frame_end = 1, 840
sc.render.fps = 30
sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = 1920, 1080, 100
sc.render.image_settings.file_format = "PNG"
sc.render.image_settings.color_mode = "RGB"
sc.render.image_settings.compression = 15
monde = bpy.data.worlds.new("nuit")
sc.world = monde
# Palette « Nuit de Plisur » (marque/generer.py) : la scène n'emploie que ces couleurs.
NUIT, CREPUSCULE, LAVANDE = "#1E1538", "#43297A", "#8E6CC9"
ROSE_AUBE, ROSE_CADRE, LUNE = "#E991B8", "#D06C8A", "#FFF4D6"
OR, CAPE = "#F2C46D", "#3E2470"
CREME, VELOURS = LUNE, CAPE
monde.color = hexa(NUIT)[:3]
nt = noeuds(monde)
fond = nt.nodes.get("Background")
fond.inputs["Color"].default_value = hexa(NUIT)
fond.inputs["Strength"].default_value = 0.35
C = (0.0, 1.0)  # centre du médaillon (x, z)
R = 2.6
CAM = 12.5  # la caméra est à y = -CAM ; l'anneau d'or, devant tout, à y = -1


def a_l_anneau(y):
    """Rayon vrai, à la profondeur y, d'un cercle qui paraît, de face, juste sous le filet de l'anneau."""
    return (R - 0.14) * (CAM + y) / (CAM - 1.0)

m_or, _ = matiere("or", OR, rugosite=0.3, metal=1.0, emission=OR, force=0.15)
m_arche, p_arche = matiere("arche", CREME, rugosite=1.0, emission=CREME, force=4.0)
m_disque, p_disque = matiere("ciel du médaillon", NUIT, rugosite=1.0, emission=CREPUSCULE, force=0.5, atelier=CREPUSCULE)
# Le ciel du médaillon, comme l'illustration : nuit en haut, crépuscule, brume lavande et rose près des collines.
nd = m_disque.node_tree
coord, sep = nd.nodes.new("ShaderNodeTexCoord"), nd.nodes.new("ShaderNodeSeparateXYZ")
plage, rampe = nd.nodes.new("ShaderNodeMapRange"), nd.nodes.new("ShaderNodeValToRGB")
plage.inputs["From Min"].default_value, plage.inputs["From Max"].default_value = -2.6, 2.6
el = rampe.color_ramp.elements
el[0].position, el[0].color = 0.0, hexa(ROSE_AUBE)
el[1].position, el[1].color = 0.82, hexa(NUIT)
for pos, coul in ((0.22, LAVANDE), (0.45, CREPUSCULE)):
    e = el.new(pos)
    e.color = hexa(coul)
nd.links.new(coord.outputs["Object"], sep.inputs[0])
nd.links.new(sep.outputs["Z"], plage.inputs["Value"])
nd.links.new(plage.outputs["Result"], rampe.inputs["Fac"])
nd.links.new(rampe.outputs["Color"], p_disque.inputs["Emission Color"])
nd.links.new(rampe.outputs["Color"], p_disque.inputs["Base Color"])
m_velours, _ = matiere("velours", CAPE, rugosite=0.85, sheen=0.7, atelier=LAVANDE)
m_ombre, _ = matiere("ombre du visage", NUIT, rugosite=1.0, atelier=NUIT)
m_colline1, _ = matiere("colline proche", CAPE, rugosite=1.0, atelier=CREPUSCULE)
m_colline2, _ = matiere("colline lointaine", CREPUSCULE, rugosite=1.0, emission=LAVANDE, force=0.08, atelier=LAVANDE)
m_rose, _ = matiere("filet rose", ROSE_CADRE, rugosite=0.4, emission=ROSE_CADRE, force=0.2)
m_etoile, _ = matiere("étoile", CREME, rugosite=1.0, emission=CREME, force=6.0)
m_lune, _ = matiere("lune", OR, rugosite=0.5, metal=0.3, emission=OR, force=2.5)

# Le médaillon : un disque de ciel et un anneau d'or, deux filets.
bm = bmesh.new()
bmesh.ops.create_circle(bm, cap_ends=True, segments=128, radius=a_l_anneau(0.9) + 0.08)
bmesh.ops.rotate(bm, verts=bm.verts, cent=(0, 0, 0), matrix=__import__("mathutils").Matrix.Rotation(math.pi / 2, 3, "X"))
disque = objet("disque", bm, m_disque)
disque.location = (C[0], 0.9, C[1])
anneaux = []
for nom, rr, epais, mat in (("anneau", R, 0.06, m_or), ("filet", R - 0.14, 0.018, m_rose)):
    bpy.ops.mesh.primitive_torus_add(major_radius=rr, minor_radius=epais, major_segments=160, minor_segments=16,
                                     location=(C[0], -1.0, C[1]), rotation=(math.pi / 2, 0, 0))
    a = bpy.context.active_object
    a.name = nom
    anneaux.append(lier(a, mat))

# L'arche de lumière en trou de serrure, derrière le gardien.
arche = plaque("arche", trou_de_serrure(0.0, 2.05, 0.66, 0.42, 0.98, -1.15), 0.5, 0.04, m_arche)

# Les collines : deux crêtes, bornées par le cercle du médaillon.
def crete(nom, y, base, amplitudes, mat):
    haut = lambda x: base + sum(a * math.sin(f * x + ph) for a, f, ph in amplitudes)
    Ri = a_l_anneau(y) - 0.02
    bas = lambda x: C[1] - math.sqrt(max(0.0, Ri * Ri - x * x))
    tous = [-Ri + i * 2 * Ri / 400 for i in range(401)]
    xs = [x for x in tous if bas(x) < haut(x) - 0.02]
    xs = [x for x in tous if xs[0] <= x <= xs[-1]]
    pts = [(x, haut(x)) for x in xs] + [(x, bas(x)) for x in reversed(xs)]
    return plaque(nom, pts, y, 0.03, mat)


collines = [crete("colline lointaine", 0.35, -0.55, [(0.25, 1.3, 0.4), (0.12, 2.9, 1.7)], m_colline2),
            crete("colline proche", 0.15, -0.95, [(0.18, 1.7, 2.1), (0.09, 4.1, 0.3)], m_colline1)]

# La cape et la capuche : un seul objet de révolution, trois formes (cylindre, silhouette, plis).
SEG, ANN = 96, 64
Z0, Z1 = -1.15, 2.08


def rayon(z):
    if z <= 1.1:
        t = (z - Z0) / (1.1 - Z0)
        return 0.84 - 0.48 * t ** 0.85
    if z <= 1.36:
        return 0.36 - 0.10 * (z - 1.1) / 0.26
    u = (z - 1.63) / 0.45
    return max(0.0, 0.345 * math.sqrt(max(0.0, 1 - u * u)))


def recul(z):
    return 0.1 * ((z - 1.36) / 0.72) ** 2 if z > 1.36 else 0.0


def plis(z, th):
    a = 0.075 * min(1.0, max(0.0, (1.1 - z) / (1.1 - Z0)))
    return 1 + a * math.sin(9 * th + 0.6 * math.sin(3 * th))


zs = [Z0 + (Z1 - Z0) * i / (ANN - 1) for i in range(ANN)]
formes = {"cylindre": [], "silhouette": [], "plis": []}
for z in zs:
    for i in range(SEG):
        th = 2 * math.pi * i / SEG
        c, s = math.cos(th), math.sin(th)
        formes["cylindre"].append((0.5 * c, 0.5 * s, z))
        r = rayon(z)
        formes["silhouette"].append((r * c, r * s + recul(z), z))
        rp = r * plis(z, th)
        formes["plis"].append((rp * c, rp * s + recul(z), z))
bm = bmesh.new()
vs = [bm.verts.new(p) for p in formes["cylindre"]]
for k in range(ANN - 1):
    for i in range(SEG):
        j = (i + 1) % SEG
        bm.faces.new((vs[k * SEG + i], vs[k * SEG + j], vs[(k + 1) * SEG + j], vs[(k + 1) * SEG + i]))
bas = bm.verts.new((0, 0, Z0))
for i in range(SEG):
    bm.faces.new((vs[(i + 1) % SEG], vs[i], bas))
bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
cape = objet("cape", bm, m_velours)
cape.shape_key_add(name="cylindre")
for nom in ("silhouette", "plis"):
    k = cape.shape_key_add(name=nom, from_mix=False)
    for idx, p in enumerate(formes[nom]):
        k.data[idx].co = p
    k.data[len(formes[nom])].co = (0, 0, Z0)
# Les plis s'ajoutent à la silhouette, pas au cylindre : sinon les deux formes se cumuleraient.
cape.data.shape_keys.key_blocks["plis"].relative_key = cape.data.shape_keys.key_blocks["silhouette"]
lisse = cape.modifiers.new("lisse", "SUBSURF")
lisse.levels = lisse.render_levels = 0

# Le visage dans l'ombre, le fermoir en trou de serrure.
bpy.ops.mesh.primitive_uv_sphere_add(segments=48, ring_count=24, radius=1.0, location=(0, -0.29, 1.58))
visage = lier(bpy.context.active_object, m_ombre)
visage.name, visage.scale = "visage", (0.165, 0.07, 0.21)
fermoir = plaque("fermoir", trou_de_serrure(0.0, 1.17, 0.045, 0.02, 0.035, 1.07), -0.375, 0.02, m_or)
bpy.ops.mesh.primitive_torus_add(major_radius=0.07, minor_radius=0.012, location=(0, -0.37, 1.15),
                                 rotation=(math.pi / 2, 0, 0))
cerclage = lier(bpy.context.active_object, m_or)

# La lune (croissant) et la constellation.
bpy.ops.mesh.primitive_cylinder_add(vertices=96, radius=0.36, depth=0.04, location=(1.45, 0.4, 2.6), rotation=(math.pi / 2, 0, 0))
lune = lier(bpy.context.active_object, m_lune)
bpy.ops.mesh.primitive_cylinder_add(vertices=96, radius=0.31, depth=0.2, location=(1.6, 0.4, 2.72), rotation=(math.pi / 2, 0, 0))
creux = bpy.context.active_object
creux.hide_render = True
creux.display_type = "WIRE"
b = lune.modifiers.new("croissant", "BOOLEAN")
b.operation, b.object = "DIFFERENCE", creux
ETOILES = [(-1.75, 2.35), (-1.3, 2.95), (-0.95, 2.45), (-1.45, 1.85), (-0.75, 1.75)]
etoiles = []
for k, (x, z) in enumerate(ETOILES):
    t = 0.09 if k != 1 else 0.13
    pts = []
    for i in range(8):
        a = math.pi / 2 + i * math.pi / 4
        rr = t if i % 2 == 0 else t * 0.28
        pts.append((x + rr * math.cos(a), z + rr * math.sin(a)))
    etoiles.append(plaque(f"étoile {k}", pts, 0.38, 0.01, m_etoile))
liens = []
for a, b2 in ((0, 1), (1, 2), (2, 0), (2, 4), (0, 3)):
    cu = bpy.data.curves.new(f"lien {a}-{b2}", "CURVE")
    cu.dimensions, cu.bevel_depth = "3D", 0.007
    sp = cu.splines.new("POLY")
    sp.points.add(1)
    (x1, z1), (x2, z2) = ETOILES[a], ETOILES[b2]
    sp.points[0].co, sp.points[1].co = (x1, 0.39, z1, 1), (x2, 0.39, z2, 1)
    o = bpy.data.objects.new(cu.name, cu)
    bpy.context.collection.objects.link(o)
    cu.materials.append(m_etoile)
    liens.append(o)

# --- Le modelage, pas à pas (images 1 à 720) ----------------------------------------------------------------------
for o in anneaux + [disque]:
    apparaitre(o, 1, 50)
apparaitre(arche, 50, 130, axe=2)
apparaitre(cape, 130, 170)
kb = cape.data.shape_keys.key_blocks
cle((kb["silhouette"], "value"), [(175, 0.0), (245, 1.0)])
cle((kb["plis"], "value"), [(250, 0.0), (320, 1.0)])
cle((lisse, "levels"), [(320, 0), (335, 1), (350, 2)])
lisse.render_levels = 2
apparaitre(visage, 355, 385)
for o in (fermoir, cerclage):
    apparaitre(o, 385, 410)
for k, o in enumerate(collines):
    apparaitre(o, 410 + 25 * k, 470 + 25 * k, axe=2)
apparaitre(lune, 500, 540)
for k, o in enumerate(etoiles):
    apparaitre(o, 540 + 12 * k, 556 + 12 * k)
for k, o in enumerate(liens):
    cle((o.data, "bevel_factor_end"), [(600 + 10 * k, 0.0), (625 + 10 * k, 1.0)])
cle((p_arche.inputs["Emission Strength"], "default_value"), [(130, 0.5), (720, 4.0), (760, 5.5), (840, 4.5)])

# La caméra tourne autour du modèle pendant l'atelier, puis revient de face pour le rendu final.
pivot = bpy.data.objects.new("pivot", None)
bpy.context.collection.objects.link(pivot)
pivot.location = (0, 0, 1.0)
cam_d = bpy.data.cameras.new("caméra")
cam_d.lens = 40
cam = bpy.data.objects.new("caméra", cam_d)
bpy.context.collection.objects.link(cam)
cam.parent = pivot
cam.location = (0, -CAM, 0.0)
cam.rotation_euler = (math.pi / 2, 0, 0)
sc.camera = cam
cle((pivot, "rotation_euler"), [(1, (0, 0, math.radians(-28))), (360, (0, 0, math.radians(22))),
                                 (620, (0, 0, math.radians(-12))), (720, (0, 0, 0)), (840, (0, 0, 0))])
cle((cam, "location"), [(720, (0, -CAM, 0.0)), (840, (0, -CAM + 0.9, 0.0))])

# Lumières du rendu final : un contre-jour crème (l'arche), une face violette douce, la lune.
for nom, loc, rot, coul, force, taille in (("face", (-2.5, -6, 2.5), (math.radians(70), 0, math.radians(-20)), LAVANDE, 140, 4),
                                           ("contre-jour", (0, 2.5, 2.2), (math.radians(-60), 0, 0), CREME, 300, 2)):
    ld = bpy.data.lights.new(nom, "AREA")
    ld.color, ld.energy, ld.size = hexa(coul)[:3], force, taille
    o = bpy.data.objects.new(nom, ld)
    o.location, o.rotation_euler = loc, rot
    bpy.context.collection.objects.link(o)


def atelier():
    sc.render.engine = "BLENDER_WORKBENCH"
    sh = sc.display.shading
    sh.light, sh.color_type = "STUDIO", "MATERIAL"
    sh.show_cavity, sh.cavity_type = True, "BOTH"
    sh.show_object_outline = True
    sh.object_outline_color = hexa(NUIT)[:3]
    sh.show_specular_highlight = True
    sc.display.render_aa = "16"


def final():
    sc.render.engine = "CYCLES"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    for t in ("OPTIX", "CUDA"):
        try:
            prefs.compute_device_type = t
            prefs.get_devices()
            break
        except Exception:
            continue
    for d in prefs.devices:
        d.use = d.type != "CPU"
    sc.cycles.device = "GPU"
    sc.cycles.samples = int(arg("--echantillons", "64"))
    sc.cycles.adaptive_threshold = 0.02
    sc.cycles.use_denoising = True
    sc.cycles.max_bounces = 6
    # « Standard » : les couleurs de la palette sortent telles quelles (le fond est la NUIT du jeu de logos).
    sc.view_settings.view_transform, sc.view_settings.look = "Standard", "None"
    fond.inputs["Strength"].default_value = 1.0


if arg("--essai"):
    atelier()
    for f in [int(x) for x in arg("--essai").split(",")]:
        sc.frame_set(f)
        sc.render.filepath = os.path.join(SORTIE, f"essai_a_{f:04d}.png")
        bpy.ops.render.render(write_still=True)
if arg("--essai-final"):
    final()
    f = int(arg("--essai-final"))
    sc.frame_set(f)
    sc.render.filepath = os.path.join(SORTIE, f"essai_f_{f:04d}.png")
    bpy.ops.render.render(write_still=True)
if "--atelier" in ARGS:
    i = ARGS.index("--atelier")
    atelier()
    sc.frame_start, sc.frame_end = int(ARGS[i + 1]), int(ARGS[i + 2])
    sc.render.filepath = os.path.join(SORTIE, "a_####")
    bpy.ops.render.render(animation=True)
if "--final" in ARGS:
    i = ARGS.index("--final")
    final()
    sc.frame_start, sc.frame_end = int(ARGS[i + 1]), int(ARGS[i + 2])
    sc.render.filepath = os.path.join(SORTIE, "f_####")
    bpy.ops.render.render(animation=True)
