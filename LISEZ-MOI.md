# OndCord : dossier de départ

Ce dossier est la racine du futur dépôt. Claude Code y trouve le design, les fonctions, l'architecture, le serveur et ses agents.

## Démarrer

```bash
unzip ondcord.zip && cd ondcord
git init -b main
git add -A && git commit -m "Dossier de départ"
claude
```

Accepte la confiance du dossier, puis envoie :

```text
Continue à partir de docs/etat.md.
```

Aucun fichier `.env` n'est à remplir pour commencer. Il servira au moment d'installer le serveur.

## Avant de commencer

- Claude Code à jour : `claude update`
- Rust par `rustup`, `git`, Docker, `gh` connecté à ton compte GitHub
- `sccache` conseillé : il évite de recompiler les mêmes bibliothèques pour chaque agent
- Environ 100 Go libres sur le disque : chaque agent a sa copie et ses fichiers de compilation. C'est une estimation large.
- Un dépôt GitHub. Public, la compilation Windows est gratuite. Privé, elle est limitée par un quota mensuel.

## Ce que tu auras à faire

Claude s'arrête à trois portes. Tu testes, tu réponds.

1. **Après les prototypes :** l'anti-écho avec ton pote sur enceintes, le partage 1080p60 dans un vrai jeu, sous Linux et sous Windows, et l'accès au serveur.
2. **Après la construction :** une soirée avec un ami, et les écrans qui n'avaient pas de maquette.
3. **Après la finition :** une semaine sans Discord.

La machine virtuelle Windows suffit pour l'interface et l'installation. **Pour l'encodage vidéo et le partage en jeu, démarre sur ton vrai Windows 11** : une machine virtuelle n'a pas accès à la RTX sans configuration spéciale.

## Vérifier ta connexion dès maintenant

1. **IPv4 publique :** compare l'adresse affichée dans l'interface de ta box avec celle de `curl -4 ifconfig.me`. Si elles sont différentes, demande une IPv4 complète à ton opérateur.
2. **Débit montant :** 50 Mb/s suffisent pour un partage regardé par 4 personnes, 250 pour le pire cas.
3. **Domaine :** il en faut un sur Cloudflare pour le tunnel. Sinon, DuckDNS gratuit avec le profil `caddy`.

## Contenu

| Dossier | Pour quoi |
|---|---|
| `PROMPT-CLAUDE-V8.md` | la consigne en cours |
| `CLAUDE.md` | les règles, lues automatiquement |
| `.claude/` | 11 agents et les permissions |
| `docs/` | fonctions, design, architecture, audio et vidéo, serveur, plan, pièges |
| `maquettes/` | les 57 images de la V8 et leur source HTML |
| `reference/` | la démo jouable du moteur 3D, à traduire en Rust |
| `assets/` | polices, icônes, décors vides, bonshommes en calques |
| `blender/` | les scènes 3D |
| `deploiement/` | base du serveur Docker |
| `outils/` | limiteur de compilations |

## Régler la vitesse

Par défaut, trois compilations en même temps. Avec 32 Go de RAM, c'est un bon départ. Pour changer :

```bash
export ONDCORD_COMPILATIONS=4
```

Chaque agent consomme ton quota Claude. Si tu atteins ta limite, demande « continue à partir de docs/etat.md » à la reprise.
