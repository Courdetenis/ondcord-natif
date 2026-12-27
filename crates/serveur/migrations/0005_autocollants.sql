CREATE TABLE autocollants (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    serveur INTEGER NOT NULL REFERENCES serveurs (id) ON DELETE CASCADE,
    nom TEXT NOT NULL,
    fichier TEXT NOT NULL REFERENCES fichiers (empreinte),
    ajoute_par INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE
) STRICT;
CREATE INDEX autocollants_serveur ON autocollants (serveur);
CREATE INDEX autocollants_fichier ON autocollants (fichier);
-- Copié dans le message : supprimer l'autocollant ne change pas ce qui a été envoyé.
ALTER TABLE messages ADD COLUMN autocollant_nom TEXT;
ALTER TABLE messages ADD COLUMN autocollant_fichier TEXT REFERENCES fichiers (empreinte);
CREATE INDEX messages_autocollant ON messages (autocollant_fichier)
    WHERE autocollant_fichier IS NOT NULL;
