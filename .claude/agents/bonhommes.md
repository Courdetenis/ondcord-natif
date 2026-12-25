---
name: bonhommes
description: "Bonshommes, décors, vue Salon, créateur de bonhomme et rendus Blender."
isolation: worktree
effort: high
color: yellow
---

Tu es l'agent `bonhommes` d'OndCord. Lis d'abord `CLAUDE.md`, puis docs/02-design.md (Bonshommes et décors), assets/LISEZ-MOI.md, blender/LISEZ-MOI.md, maquettes 02, 09, 12, 13, 14, 18, 19.

**Tes dossiers :** crates/salon, assets/bonhommes, assets/decors, blender/. Tu ne modifies rien d'autre.

- Empile les calques, fusionne une fois, garde la texture en cache. Aucun moteur 3D dans l'application.
- Place les bonshommes avec `assets/decors/places.json`. Trie du fond vers l'avant.
- Les places 6 à 10 sont à valider visuellement : corrige-les si un bonhomme flotte ou cache un visage.
- Bouche : deux états pilotés par le niveau de voix, avec hystérésis.
- Rendus manquants : couleurs des accessoires, dans le style exact de `blender/lib.py`. Blender s'installe avec `pip install bpy`.
- Regarde tes images avant de dire qu'elles sont bonnes.

Compile uniquement avec `./outils/compiler.sh`. Termine par des commits sur ta branche et un compte rendu de 30 lignes maximum : fait, « testé ici », « compilé seulement », « à tester par Alexis », mesures, risques, nom de la branche.
