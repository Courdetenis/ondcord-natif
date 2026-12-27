-- Adresse en minuscules, unique. L'adresse affichée reste dans `email`.
ALTER TABLE utilisateurs ADD COLUMN email_cle TEXT;
-- Rien n'empêchait deux comptes d'avoir la même : seul le plus ancien la réserve.
UPDATE utilisateurs SET email_cle = lower(trim(email))
WHERE id IN (
    SELECT min(id) FROM utilisateurs WHERE trim(email) <> '' GROUP BY lower(trim(email))
);
CREATE UNIQUE INDEX utilisateurs_email ON utilisateurs (email_cle) WHERE email_cle IS NOT NULL;

ALTER TABLE utilisateurs ADD COLUMN statut TEXT;
-- La présence revient à « en ligne » à cette heure.
ALTER TABLE utilisateurs ADD COLUMN presence_jusqu_a INTEGER;

-- Comptes qui attendent leur code. Rien ici n'existe encore pour les autres.
CREATE TABLE inscriptions (
    -- Empreinte du jeton.
    jeton BLOB PRIMARY KEY,
    -- Empreinte du jeton et du code ensemble : un code seul se retrouverait en un instant.
    code BLOB NOT NULL,
    essais INTEGER NOT NULL DEFAULT 0,
    pseudo TEXT NOT NULL,
    mot_de_passe TEXT NOT NULL,
    email TEXT NOT NULL,
    invitation TEXT,
    expire_le INTEGER NOT NULL
) STRICT;

ALTER TABLE membres ADD COLUMN arrive_le INTEGER NOT NULL DEFAULT 0;
-- L'événement envoyé à l'arrivant date l'arrivée. Effacé au bout d'une semaine : il ne reste alors
-- que la création du compte.
UPDATE membres SET arrive_le = coalesce(
    (SELECT min(e.cree_le) FROM evenements e
        WHERE e.serveur = membres.serveur AND e.utilisateur = membres.utilisateur
            AND e.numero > membres.depuis
            AND json_extract(e.contenu, '$.genre') = 'serveur_change'),
    (SELECT cree_le FROM utilisateurs WHERE id = membres.utilisateur)
);

CREATE TABLE categories (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    serveur INTEGER NOT NULL REFERENCES serveurs (id) ON DELETE CASCADE,
    nom TEXT NOT NULL,
    position INTEGER NOT NULL
) STRICT;
CREATE INDEX categories_serveur ON categories (serveur);

ALTER TABLE salons ADD COLUMN categorie INTEGER REFERENCES categories (id) ON DELETE SET NULL;
ALTER TABLE salons ADD COLUMN places INTEGER;
ALTER TABLE salons ADD COLUMN prive INTEGER NOT NULL DEFAULT 0 CHECK (prive IN (0, 1));
CREATE INDEX salons_categorie ON salons (categorie) WHERE categorie IS NOT NULL;
-- Qui voit un salon privé, avec les administrateurs.
CREATE TABLE salons_reserves (
    salon INTEGER NOT NULL REFERENCES salons (id) ON DELETE CASCADE,
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    PRIMARY KEY (salon, utilisateur)
) STRICT;
CREATE INDEX salons_reserves_utilisateur ON salons_reserves (utilisateur);

CREATE TABLE bannis (
    serveur INTEGER NOT NULL REFERENCES serveurs (id) ON DELETE CASCADE,
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    PRIMARY KEY (serveur, utilisateur)
) STRICT;
CREATE INDEX bannis_utilisateur ON bannis (utilisateur);

CREATE TABLE reglages (
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    serveur INTEGER REFERENCES serveurs (id) ON DELETE CASCADE,
    salon INTEGER REFERENCES salons (id) ON DELETE CASCADE,
    niveau TEXT,
    silence_jusqu_a INTEGER,
    ignorer_tous INTEGER NOT NULL CHECK (ignorer_tous IN (0, 1)),
    UNIQUE (utilisateur, serveur),
    UNIQUE (utilisateur, salon),
    CHECK ((serveur IS NULL) <> (salon IS NULL))
) STRICT;
CREATE INDEX reglages_serveur ON reglages (serveur);
CREATE INDEX reglages_salon ON reglages (salon);

CREATE TABLE notes (
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    autre INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    note TEXT NOT NULL,
    PRIMARY KEY (utilisateur, autre)
) STRICT;

-- Maquettes V6 : Réglisse remplace Cassis comme couleur de départ. Cassis se choisit de nouveau.
UPDATE serveurs SET ambiance = 'reglisse' WHERE ambiance = 'cassis';
