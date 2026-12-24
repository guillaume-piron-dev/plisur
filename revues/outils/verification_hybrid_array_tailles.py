"""Lancer : python -I -X utf8 -B revues/outils/verification_hybrid_array_tailles.py <src/sizes.rs de hybrid-array 0.4.16>
Toutes les conversions de pointeurs de hybrid-array reposent sur une seule égalité : pour chaque type taille UN,
<UN as Unsigned>::USIZE == la longueur du tableau [T; N] que sizes.rs lui associe. Ce script relit sizes.rs et la
vérifie pour chaque paire « N => UN » (le nom de typenum porte sa valeur) et pour chaque type défini sur place par
uint!(bits), bits de poids faible en tête, dont il recalcule la valeur ; il relit aussi la définition de uint!."""
import re, sys
src = open(sys.argv[1], encoding="utf-8").read()
ecarts = 0
def ecart(t):
    global ecarts
    ecarts += 1; print("ÉCART", t)
corps = re.sub(r"//[^\n]*", "", src)
regles = re.findall(r"\((\d) \$\(\$bs:tt\)\*\) => \{ UInt< uint!\(\$\(\$bs\)\*\), B(\d) > \}", corps)
if sorted(regles) != [("0", "0"), ("1", "1")]: ecart(f"définition de uint! inattendue : {regles}")
if not re.search(r"\(\) => \{ UTerm \}", corps): ecart("cas de base de uint! absent")
definis = {}
for nom, bits in re.findall(r"pub type (U\d+) = uint!\(([01 ]+)\);", corps):
    b = bits.split(); valeur = sum(int(x) << i for i, x in enumerate(b))
    definis[nom] = valeur
    if valeur != int(nom[1:]): ecart(f"{nom} = uint!({bits}) vaut {valeur}")
paires = re.findall(r"(\d+)\s*=>\s*(U\d+)\s*,", corps)
for n, nom in paires:
    if int(n) != int(nom[1:]): ecart(f"{n} => {nom}")
    if nom in definis and definis[nom] != int(n): ecart(f"{n} => {nom} défini à {definis[nom]}")
vus = [int(n) for n, _ in paires]
if len(vus) != len(set(vus)): ecart("une longueur est déclarée deux fois")
print(f"hybrid-array, sizes.rs : {len(paires)} paires longueur => type, {len(definis)} types définis par uint! ; écarts : {ecarts}")
sys.exit(1 if ecarts else 0)
