---
name: nouvelle-fonction
description: Ajouter une fonction au projet Plisur (transfert de fichiers sécurisé) en commençant par le modèle de menaces. Utiliser dès qu'une demande ajoute un comportement au serveur, au facteur, à l'administration ou au client, même petit.
---

# Ajouter une fonction sans agrandir la surface d'attaque par accident

Des fonctions ajoutées vite, simulées ou démarrées « pour plus tard » finissent en surface d'attaque et en promesses
que rien ne tient. Ici, une fonction existe entièrement ou n'existe pas.

## Étapes

1. **Reformuler le besoin** en une phrase d'usage (« le cabinet doit pouvoir… »). Si le besoin peut être couvert sans
   code, le dire.
2. **Vérifier qu'elle est autorisée** par l'architecture (`docs/04_architecture.md`, décisions D1 à D7). Une fonction
   qui demande HTTP, une console web, l'exécution d'un fichier, une commande externe, du clair sur le serveur ou une
   clé privée côté serveur **n'est pas faite** : expliquer pourquoi et proposer une alternative ou une décision à
   Guillaume (`docs/09_questions_ouvertes.md`).
3. **Modèle de menaces d'abord.** Ajouter dans `docs/03_modele_de_menaces.md` les nouvelles menaces (`M-xx`), et dans
   `docs/06_exigences_de_securite.md` les exigences et leur vérification (`EXG-xx`).
4. **Tests d'abord**, y compris négatifs : entrées hostiles (octets nuls, `..`, liens symboliques, tailles extrêmes,
   messages hors séquence), droits insuffisants, disque plein. Pour tout nouveau lecteur : une cible de fuzzing.
5. **Code** : Rust sans `unsafe`, erreurs typées, lecture bornée, pas de panique sur entrée externe, pas de nouvelle
   dépendance sans justification écrite dans `docs/dependances.md` (nom, rôle, mainteneurs, avis de sécurité connus).
6. **Revue** avec la skill `revue-securite`.
7. **Documentation** : mettre à jour le doc concerné et le journal des changements. Ne jamais décrire comme faite une
   fonction qui n'est pas entièrement testée.
