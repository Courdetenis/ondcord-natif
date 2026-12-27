# Compatibilité D-Bus

Copie de zbus 5.19.0 (crates.io), licence MIT conservée. Le paquet publié a pour SHA-256 `5db4be7c075cb421e4b7ee645541604239bd243ba7c357511f4ff3a74b555907`. Les exemples, bancs et tests d'intégration amont sont exclus du manifeste normalisé. Les sources de la bibliothèque sont inchangées sauf `src/message/field_code.rs` et `src/message/fields.rs`.

GPUI 0.3.0 et son adaptateur d'accessibilité Linux utilisent encore la série 5. Le lecteur de champs reprend la règle de compatibilité de zbus 6.9.0. Supprimer cette copie et les deux sections de substitution correspondantes quand les dépendances acceptent la série corrigée. RustSec ne vérifie pas cette copie locale. Surveiller les avis concernant la série 5 séparément.

Depuis la racine, la vérification en mémoire ne contacte aucun bus du bureau.

```bash
RUSTC_WRAPPER=/usr/bin/env ./outils/compiler.sh test --locked --manifest-path correctifs/zbus/Cargo.toml --lib extension_compatible_entre_deux_champs_connus
```
