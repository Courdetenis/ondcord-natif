CREATE TABLE sons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    serveur INTEGER NOT NULL REFERENCES serveurs (id) ON DELETE CASCADE,
    nom TEXT NOT NULL,
    icone TEXT NOT NULL,
    couleur TEXT NOT NULL,
    position INTEGER NOT NULL,
    duree_ms INTEGER NOT NULL,
    fichier TEXT NOT NULL REFERENCES fichiers (empreinte),
    ajoute_par INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE
) STRICT;
CREATE INDEX sons_serveur ON sons (serveur);
CREATE INDEX sons_fichier ON sons (fichier);
