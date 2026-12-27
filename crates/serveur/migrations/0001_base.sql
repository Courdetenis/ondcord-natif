-- AUTOINCREMENT partout : un numéro effacé ne resert jamais. Un vieux jeton vocal ou un vieil
-- événement ne peut donc pas désigner une chose plus récente.
-- Dates en millisecondes UTC. Les énumérations gardent le texte de `protocole`.

CREATE TABLE utilisateurs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    pseudo TEXT NOT NULL,
    cle TEXT NOT NULL UNIQUE,
    mot_de_passe TEXT NOT NULL,
    email TEXT,
    description TEXT NOT NULL DEFAULT '',
    bonhomme TEXT NOT NULL,
    presence TEXT NOT NULL DEFAULT 'en_ligne',
    activite TEXT,
    connecte INTEGER NOT NULL DEFAULT 0,
    vu_le INTEGER,
    etat_vocal TEXT NOT NULL,
    -- Session qui a demandé le dernier accès vocal. Vide : plus aucun droit d'être dans un salon.
    vocal_session INTEGER REFERENCES sessions (id) ON DELETE SET NULL,
    cree_le INTEGER NOT NULL
) STRICT;

CREATE TABLE sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    empreinte BLOB NOT NULL UNIQUE,
    expire_le INTEGER NOT NULL
) STRICT;
CREATE INDEX sessions_utilisateur ON sessions (utilisateur);
CREATE INDEX utilisateurs_vocal ON utilisateurs (vocal_session);

CREATE TABLE fichiers (
    empreinte TEXT PRIMARY KEY,
    type_mime TEXT NOT NULL,
    octets INTEGER NOT NULL,
    largeur INTEGER,
    hauteur INTEGER
) STRICT;
-- Qui a envoyé quoi : connaître une empreinte ne suffit pas pour joindre un fichier.
CREATE TABLE envois (
    fichier TEXT NOT NULL REFERENCES fichiers (empreinte) ON DELETE CASCADE,
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    nom TEXT NOT NULL,
    envoye_le INTEGER NOT NULL,
    PRIMARY KEY (fichier, utilisateur)
) STRICT;

CREATE TABLE serveurs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    nom TEXT NOT NULL,
    image TEXT NOT NULL,
    ambiance TEXT NOT NULL,
    fichier TEXT REFERENCES fichiers (empreinte)
        GENERATED ALWAYS AS (json_extract(image, '$.envoyee')) VIRTUAL
) STRICT;
CREATE INDEX serveurs_fichier ON serveurs (fichier);

CREATE TABLE membres (
    serveur INTEGER NOT NULL REFERENCES serveurs (id) ON DELETE CASCADE,
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    -- Les événements jusqu'à ce numéro datent d'avant son arrivée.
    depuis INTEGER NOT NULL,
    PRIMARY KEY (serveur, utilisateur)
) STRICT;
CREATE INDEX membres_utilisateur ON membres (utilisateur);
CREATE UNIQUE INDEX un_proprietaire ON membres (serveur) WHERE role = 'proprietaire';

CREATE TABLE invitations (
    code TEXT PRIMARY KEY,
    serveur INTEGER NOT NULL REFERENCES serveurs (id) ON DELETE CASCADE,
    par INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    restantes INTEGER,
    expire_le INTEGER
) STRICT;
CREATE INDEX invitations_serveur ON invitations (serveur);

-- Sans serveur : une conversation privée.
CREATE TABLE salons (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    serveur INTEGER REFERENCES serveurs (id) ON DELETE CASCADE,
    nom TEXT NOT NULL,
    genre TEXT NOT NULL,
    position INTEGER NOT NULL
) STRICT;
CREATE INDEX salons_serveur ON salons (serveur);

CREATE TABLE conversations (
    salon INTEGER PRIMARY KEY REFERENCES salons (id) ON DELETE CASCADE,
    a INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    b INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    UNIQUE (a, b),
    CHECK (a < b)
) STRICT;
CREATE INDEX conversations_b ON conversations (b);

CREATE TABLE messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    salon INTEGER NOT NULL REFERENCES salons (id) ON DELETE CASCADE,
    auteur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    texte TEXT NOT NULL,
    -- Texte sans accent ni majuscule, pour la recherche.
    cherchable TEXT NOT NULL,
    reponse_a INTEGER REFERENCES messages (id) ON DELETE SET NULL,
    envoye_le INTEGER NOT NULL,
    modifie_le INTEGER,
    cle TEXT NOT NULL,
    UNIQUE (auteur, cle)
) STRICT;
CREATE INDEX messages_salon ON messages (salon, id);
CREATE INDEX messages_auteur ON messages (salon, auteur);
CREATE INDEX messages_reponse ON messages (reponse_a) WHERE reponse_a IS NOT NULL;

CREATE TABLE mentions (
    message INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    PRIMARY KEY (message, utilisateur)
) STRICT;

CREATE TABLE pieces_jointes (
    message INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    rang INTEGER NOT NULL,
    fichier TEXT NOT NULL REFERENCES fichiers (empreinte),
    nom TEXT NOT NULL,
    PRIMARY KEY (message, rang)
) STRICT;
CREATE INDEX pieces_jointes_fichier ON pieces_jointes (fichier);

CREATE TABLE reactions (
    message INTEGER NOT NULL REFERENCES messages (id) ON DELETE CASCADE,
    symbole TEXT NOT NULL,
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    PRIMARY KEY (message, symbole, utilisateur)
) STRICT;

CREATE TABLE lectures (
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    salon INTEGER NOT NULL REFERENCES salons (id) ON DELETE CASCADE,
    dernier_lu INTEGER NOT NULL,
    PRIMARY KEY (utilisateur, salon)
) STRICT;
CREATE INDEX lectures_salon ON lectures (salon);

-- Vue de `utilisateur` sur `autre` : une amitié prend deux lignes, un blocage une seule.
CREATE TABLE relations (
    utilisateur INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    autre INTEGER NOT NULL REFERENCES utilisateurs (id) ON DELETE CASCADE,
    etat TEXT NOT NULL,
    depuis INTEGER NOT NULL,
    PRIMARY KEY (utilisateur, autre),
    CHECK (utilisateur <> autre)
) STRICT;
CREATE INDEX relations_autre ON relations (autre);

-- Une ligne par personne : une seule présence à la fois.
CREATE TABLE vocaux (
    utilisateur INTEGER PRIMARY KEY REFERENCES utilisateurs (id) ON DELETE CASCADE,
    salon INTEGER NOT NULL REFERENCES salons (id) ON DELETE CASCADE,
    -- Connexion LiveKit : le départ de l'ancienne ne doit pas effacer la nouvelle.
    sid TEXT NOT NULL,
    depuis INTEGER NOT NULL
) STRICT;
CREATE INDEX vocaux_salon ON vocaux (salon);

-- Livré à `utilisateur` s'il est donné, et seulement aux membres de `serveur` s'il est donné.
-- Effacer un message ou un salon efface aussi les événements qui le contiennent.
CREATE TABLE evenements (
    numero INTEGER PRIMARY KEY AUTOINCREMENT,
    contenu TEXT NOT NULL,
    utilisateur INTEGER REFERENCES utilisateurs (id) ON DELETE CASCADE,
    serveur INTEGER REFERENCES serveurs (id) ON DELETE CASCADE,
    salon INTEGER REFERENCES salons (id) ON DELETE CASCADE,
    message INTEGER REFERENCES messages (id) ON DELETE CASCADE,
    cree_le INTEGER NOT NULL,
    CHECK (utilisateur IS NOT NULL OR serveur IS NOT NULL)
) STRICT;
CREATE INDEX evenements_serveur ON evenements (serveur);
CREATE INDEX evenements_salon ON evenements (salon);
CREATE INDEX evenements_message ON evenements (message);
