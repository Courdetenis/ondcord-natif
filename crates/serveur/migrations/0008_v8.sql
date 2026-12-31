-- Ce que tout le monde fait quand le son se joue. Même règle que `Geste::d_un_son`.
ALTER TABLE sons ADD COLUMN reaction TEXT NOT NULL DEFAULT 'sursaut';
UPDATE sons SET reaction = 'danse' WHERE duree_ms > 3000;

-- Le bonhomme vient de la conversion faite par `base::convertir_bonshommes`, et la personne ne l'a
-- pas encore refait.
ALTER TABLE utilisateurs ADD COLUMN bonhomme_converti INTEGER NOT NULL DEFAULT 0
    CHECK (bonhomme_converti IN (0, 1));

-- Les événements gardés contiennent d'anciens bonshommes et des sons sans réaction, illisibles pour
-- la nouvelle application. Un numéro sauté oblige même un client à jour à redemander l'état complet.
-- Les messages ont leur table : rien ne se perd.
DELETE FROM evenements;
UPDATE sqlite_sequence SET seq = seq + 1 WHERE name = 'evenements';
