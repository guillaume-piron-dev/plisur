# Diorama 2,5D du gardien (Blender 5.0, Cycles) : les formes de l'illustration, découpées par decouper.py (fond, arche,
# gardien, premier plan, cadre), posées sur des plans à des profondeurs différentes ; la caméra tourne un peu autour,
# et la profondeur apparaît sans rien perdre du rendu de l'illustration.
#
#   blender --background --factory-startup --python diorama_blender.py -- --calques <dossier> --essai 1,90,180
#   blender --background --factory-startup --python diorama_blender.py -- --calques <dossier> --rendu 1 180
#
# Images : PLISUR_SORTIE (par défaut %TEMP%\plisur_diorama), d_####.png.
import math
import os
import sys

import bpy

ARGS = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
SORTIE = os.environ.get("PLISUR_SORTIE", os.path.join(os.environ.get("TEMP", "/tmp"), "plisur_diorama"))
os.makedirs(SORTIE, exist_ok=True)


def arg(nom, defaut=None):
    return ARGS[ARGS.index(nom) + 1] if nom in ARGS else defaut


CALQUES = arg("--calques", os.path.join(os.path.dirname(os.path.abspath(__file__)), "calques"))
W_PX, H_PX, CX, CY = 1408, 1760, 705, 775   # l'illustration et le centre de son médaillon
ECH = 1 / 400                                # mètres par pixel
D = 8.0                                      # distance de la caméra au plan du gardien
# (calque, profondeur : positive = plus loin)
PLANS = [("fond", 0.9), ("arche", 0.45), ("gardien", 0.0), ("premier_plan", -0.25), ("cadre", -0.5)]

bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.frame_start, sc.frame_end = 1, 180
sc.render.fps = 30
sc.render.resolution_x, sc.render.resolution_y, sc.render.resolution_percentage = 1920, 1080, 100
sc.render.image_settings.file_format = "PNG"
sc.render.image_settings.color_mode = "RGB"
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
sc.cycles.samples = int(arg("--echantillons", "16"))
sc.cycles.use_denoising = False
sc.cycles.transparent_max_bounces = 16
sc.view_settings.view_transform, sc.view_settings.look = "Standard", "None"
monde = bpy.data.worlds.new("fond")
sc.world = monde
monde.use_nodes = True
fond_monde = monde.node_tree.nodes.get("Background")
fond_monde.inputs["Color"].default_value = (0.003, 0.0035, 0.021, 1)  # le bleu nuit des bords de l'illustration
_coul = os.path.join(CALQUES, "fond_couleur.txt")
if os.path.exists(_coul):  # la couleur exacte des bords, écrite par decouper.py (sRVB 0-255, convertie en linéaire)
    _lin = lambda c: (c / 255) / 12.92 if c / 255 <= 0.04045 else ((c / 255 + 0.055) / 1.055) ** 2.4
    fond_monde.inputs["Color"].default_value = (*[_lin(float(v)) for v in open(_coul).read().split()], 1)
fond_monde.inputs["Strength"].default_value = 1.0


def plan(nom, y):
    img = bpy.data.images.load(os.path.join(CALQUES, f"{nom}.png"))
    img.alpha_mode = "STRAIGHT"
    m = bpy.data.materials.new(nom)
    m.use_nodes = True
    nt = m.node_tree
    nt.nodes.clear()
    tex = nt.nodes.new("ShaderNodeTexImage")
    tex.image = img
    tex.interpolation = "Cubic"
    em = nt.nodes.new("ShaderNodeEmission")
    tr = nt.nodes.new("ShaderNodeBsdfTransparent")
    mix = nt.nodes.new("ShaderNodeMixShader")
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    nt.links.new(tex.outputs["Color"], em.inputs["Color"])
    nt.links.new(tex.outputs["Alpha"], mix.inputs["Fac"])
    nt.links.new(tr.outputs[0], mix.inputs[1])
    nt.links.new(em.outputs[0], mix.inputs[2])
    nt.links.new(mix.outputs[0], out.inputs["Surface"])
    try:
        m.blend_method = "BLEND"
    except AttributeError:
        pass
    k = (D + y) / D  # plus loin, plus grand : chaque calque se recouvre exactement, vu de face
    bpy.ops.mesh.primitive_plane_add(size=1, location=(0, y, 0), rotation=(math.pi / 2, 0, 0))
    o = bpy.context.active_object
    o.name = nom
    o.scale = (W_PX * ECH * k, H_PX * ECH * k, 1)
    # Centre du médaillon en (0, 0) : le plan se décale de l'écart entre son centre et celui du médaillon.
    o.location.x = (W_PX / 2 - CX) * ECH * k
    o.location.z = (CY - H_PX / 2) * ECH * k
    o.data.materials.append(m)
    return o


for nom, y in PLANS:
    plan(nom, y)

pivot = bpy.data.objects.new("pivot", None)
bpy.context.collection.objects.link(pivot)
cam_d = bpy.data.cameras.new("caméra")
cam_d.lens = 50
cam = bpy.data.objects.new("caméra", cam_d)
bpy.context.collection.objects.link(cam)
cam.parent = pivot
cam.location = (0, -D, 0)
cam.rotation_euler = (math.pi / 2, 0, 0)
sc.camera = cam
for f, rz, rx, dist in ((1, -6, 2, D), (90, 0, 0, D - 0.35), (180, 6, -2, D - 0.7)):
    pivot.rotation_euler = (math.radians(rx), 0, math.radians(rz))
    pivot.keyframe_insert("rotation_euler", frame=f)
    cam.location = (0, -dist, 0)
    cam.keyframe_insert("location", frame=f)

if arg("--essai"):
    for f in [int(x) for x in arg("--essai").split(",")]:
        sc.frame_set(f)
        sc.render.filepath = os.path.join(SORTIE, f"essai_d_{f:04d}.png")
        bpy.ops.render.render(write_still=True)
if "--rendu" in ARGS:
    i = ARGS.index("--rendu")
    sc.frame_start, sc.frame_end = int(ARGS[i + 1]), int(ARGS[i + 2])
    sc.render.filepath = os.path.join(SORTIE, "d_####")
    bpy.ops.render.render(animation=True)
