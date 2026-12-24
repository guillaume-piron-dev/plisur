"""Découpe l'illustration du gardien en calques (fond, arche, gardien, premier plan, cadre) pour un diorama 2,5D."""
import sys
import cv2
import numpy as np
from PIL import Image

SRC, SORTIE = sys.argv[1], sys.argv[2]
img = cv2.cvtColor(np.array(Image.open(SRC).convert("RGB")), cv2.COLOR_RGB2BGR)
H, W = img.shape[:2]
CX, CY, R = 705, 775, 570
yy, xx = np.mgrid[0:H, 0:W]
dist = np.hypot(xx - CX, yy - CY)
interieur = (dist < R - 22).astype(np.uint8)
lab = cv2.cvtColor(img, cv2.COLOR_BGR2LAB)
L = lab[:, :, 0]

# L'arche : la grande zone claire de l'intérieur (la lune est une autre composante, plus petite).
clair = ((L > 175) & (interieur > 0)).astype(np.uint8)
clair = cv2.morphologyEx(clair, cv2.MORPH_CLOSE, np.ones((9, 9), np.uint8))
n, etq, stats, _ = cv2.connectedComponentsWithStats(clair)
arche = (etq == 1 + np.argmax(stats[1:, cv2.CC_STAT_AREA])).astype(np.uint8)
x, y, w, h = cv2.boundingRect(arche)
print("arche", x, y, w, h)

# Le gardien : un contour tracé à la main sur l'illustration (coordonnées pleine taille), affiné par GrabCut à
# l'intérieur de ce contour seulement : la cape ne déborde jamais sur les collines.
CONTOUR = np.array([(704, 362), (660, 400), (636, 480), (600, 600), (570, 760), (540, 900), (510, 1040), (478, 1125),
                    (950, 1125), (912, 1040), (880, 900), (850, 760), (820, 600), (782, 480), (752, 400)], np.int32)
zone = np.zeros((H, W), np.uint8)
cv2.fillPoly(zone, [CONTOUR], 1)
large = cv2.dilate(zone, np.ones((41, 41), np.uint8))
gm = np.full((H, W), cv2.GC_BGD, np.uint8)
gm[large > 0] = cv2.GC_PR_BGD
gm[(zone > 0) & (L < 110)] = cv2.GC_PR_FGD
etroit = cv2.erode(zone, np.ones((61, 61), np.uint8))
gm[(etroit > 0) & (L < 90)] = cv2.GC_FGD
gm[arche > 0] = cv2.GC_BGD
bgd, fgd = np.zeros((1, 65), np.float64), np.zeros((1, 65), np.float64)
cv2.grabCut(img, gm, None, bgd, fgd, 6, cv2.GC_INIT_WITH_MASK)
gardien = (((gm == cv2.GC_FGD) | (gm == cv2.GC_PR_FGD)) & (large > 0)).astype(np.uint8)
n, etq, stats, _ = cv2.connectedComponentsWithStats(gardien)
gardien = (etq == 1 + np.argmax(stats[1:, cv2.CC_STAT_AREA])).astype(np.uint8)
gardien = cv2.morphologyEx(gardien, cv2.MORPH_CLOSE, np.ones((7, 7), np.uint8))
# Les trous (le fermoir doré, plus clair que la cape) font partie du gardien.
contours, _ = cv2.findContours(gardien, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
gardien = np.zeros_like(gardien)
cv2.drawContours(gardien, contours, -1, 1, thickness=cv2.FILLED)
print("gardien", cv2.boundingRect(gardien))

# Le premier plan : la colline sombre du bas, sous la cape, au bord très doux (pas de couture qui se voie).
premier = ((yy > 1150) & (interieur > 0)).astype(np.uint8)
premier[gardien > 0] = 0

# Le cadre : l'anneau d'or et ses ornements (pixels dorés hors de l'intérieur, plus l'anneau lui-même).
b, g, r = [img[:, :, i].astype(np.int16) for i in range(3)]
dore = (r > 110) & (r - b > 25) & (g > 80)
cadre = (((dist >= R - 24) & (dist <= R + 14)) | (dore & (dist >= R - 24) & (yy < CY + R + 60))).astype(np.uint8)
cadre = cv2.dilate(cadre, np.ones((3, 3), np.uint8))


def adoucir(m, k=5):
    return cv2.GaussianBlur((m * 255).astype(np.uint8), (k, k), 0)


def ecrire(nom, couleur, alpha):
    rgba = np.dstack([cv2.cvtColor(couleur, cv2.COLOR_BGR2RGB), alpha])
    Image.fromarray(rgba).save(f"{SORTIE}/{nom}.png")


# Le fond : tout, sauf l'arche, le gardien et le cadre, bouchés par inpainting (ce qui se découvre en bougeant) ;
# le cadre ôté du fond, sinon il apparaît deux fois quand la caméra tourne.
trou = cv2.dilate(((arche | gardien | cadre) > 0).astype(np.uint8), np.ones((15, 15), np.uint8))
petit = cv2.resize(img, (W // 2, H // 2), interpolation=cv2.INTER_AREA)
fond = cv2.inpaint(petit, cv2.resize(trou, (W // 2, H // 2), interpolation=cv2.INTER_NEAREST), 12, cv2.INPAINT_TELEA)
fond = cv2.resize(fond, (W, H), interpolation=cv2.INTER_CUBIC)
fond = np.where(trou[:, :, None] > 0, fond, img)
# Sous le cadre, le bleu nuit des bords plutôt qu'un flou doré : quand le cadre glisse, on voit le bord d'une fenêtre.
fond[cv2.dilate(cadre, np.ones((15, 15), np.uint8)) > 0] = cv2.mean(img[:200, :200])[:3]
# Sous le médaillon, le titre de l'affiche (« LE GARDIEN ») n'a rien à faire dans le diorama : fond uni à la place.
fond[CY + R + 50:] = cv2.mean(img[:200, :200])[:3]
# Bords du fond fondus sur 90 px dans la couleur du monde de Blender (écrite à côté), pour qu'aucun rectangle ne se voie.
bord = np.minimum(np.minimum(xx, W - 1 - xx), np.minimum(yy, H - 1 - yy))
ecrire("fond", fond, (np.clip(bord / 90.0, 0, 1) * 255).astype(np.uint8))
b, g, r = cv2.mean(img[:200, :200])[:3]
open(f"{SORTIE}/fond_couleur.txt", "w").write(f"{r:.1f} {g:.1f} {b:.1f}\n")
# L'arche, bouchée sous le gardien par sa propre couleur moyenne, adoucie.
arche_coul = img.copy()
moy = cv2.mean(img, mask=arche)[:3]
sous = cv2.dilate(gardien, np.ones((11, 11), np.uint8)) & cv2.dilate(arche, np.ones((61, 61), np.uint8))
arche_coul[sous > 0] = moy
arche_alpha = adoucir(np.clip(arche + sous, 0, 1), 7)
ecrire("arche", arche_coul, arche_alpha)
ecrire("gardien", img, adoucir(gardien, 5))
ecrire("premier_plan", img, adoucir(premier, 61))
ecrire("cadre", img, adoucir(cadre, 3))
# Planche de contrôle
ctrl = img.copy() // 3
ctrl[arche > 0] = (60, 200, 230)
ctrl[gardien > 0] = (200, 80, 160)
ctrl[premier > 0] = (80, 180, 80)
ctrl[cadre > 0] = (40, 180, 255)
cv2.imwrite(f"{SORTIE}/controle.png", cv2.resize(ctrl, (W // 2, H // 2)))
