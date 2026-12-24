#!/bin/bash
# Lancer depuis la racine du dépôt : bash revues/outils/mutations_hybrid_array_tailles.sh
# Trois fautes introduites dans une copie de src/sizes.rs de hybrid-array 0.4.16 (pris dans le cache de cargo) :
# verification_hybrid_array_tailles.py doit les voir toutes (code 1).
f=$(ls -d ~/.cargo/registry/src/index.crates.io-*/hybrid-array-0.4.16/src/sizes.rs | head -1)
v=revues/outils/verification_hybrid_array_tailles.py
d=$(mktemp -d)
sed -E '0,/\b17 => U17,/s//17 => U18,/' "$f" > "$d/m1.rs"                       # une paire fausse
sed -E '0,/(pub type U[0-9]+ = uint!\()0 /s//\11 /' "$f" > "$d/m2.rs"            # un bit faux dans un uint!
sed -E 's/(UInt< uint!\(\$\(\$bs\)\*\), )B1 >/\1B0 >/' "$f" > "$d/m3.rs"          # la règle du bit 1 de uint! fausse
for m in m1 m2 m3; do
  if cmp -s "$f" "$d/$m.rs"; then echo "$m : mutation non appliquée"; continue; fi
  python3 -I -X utf8 -B "$v" "$d/$m.rs" | tail -1; echo "$m code ${PIPESTATUS[0]}"
done
rm -r "$d"
