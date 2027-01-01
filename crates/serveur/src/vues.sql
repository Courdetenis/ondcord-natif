-- Vues temporaires, créées à chaque connexion : elles suivent toujours la version du programme.
-- Les droits de lecture n'existent qu'ici.

-- Qui lit quel salon.
CREATE TEMP VIEW acces AS
SELECT m.utilisateur, s.id AS salon, s.serveur
FROM salons s JOIN membres m ON m.serveur = s.serveur
WHERE NOT s.prive OR m.role <> 'membre' OR EXISTS (
    SELECT 1 FROM salons_reserves r WHERE r.salon = s.id AND r.utilisateur = m.utilisateur
)
UNION ALL SELECT a, salon, NULL FROM conversations
UNION ALL SELECT b, salon, NULL FROM conversations;

-- Qui voit la présence de qui.
CREATE TEMP VIEW proches AS
SELECT x.utilisateur AS moi, y.utilisateur AS autre
FROM membres x JOIN membres y ON y.serveur = x.serveur
UNION SELECT utilisateur, autre FROM relations WHERE etat = 'ami';

-- Qui voit le profil de qui : aussi l'auteur d'un message qui a quitté le serveur.
CREATE TEMP VIEW connus AS
SELECT moi, autre FROM proches
UNION SELECT id, id FROM utilisateurs
UNION SELECT utilisateur, autre FROM relations
UNION SELECT a, b FROM conversations
UNION SELECT b, a FROM conversations
-- La liste des bannis, pour ceux qui peuvent les débannir.
UNION SELECT m.utilisateur, b.utilisateur FROM bannis b
    JOIN membres m ON m.serveur = b.serveur AND m.role <> 'membre'
UNION SELECT x.utilisateur, u.id FROM acces x JOIN utilisateurs u
WHERE EXISTS (SELECT 1 FROM messages m WHERE m.salon = x.salon AND m.auteur = u.id);

CREATE TEMP VIEW vus AS
SELECT moi, id, json_object(
    'id', id, 'pseudo', pseudo, 'description', description, 'bonhomme', json(bonhomme),
    'photo', photo,
    'presence', CASE WHEN moi = id OR visible THEN presence ELSE 'hors_ligne' END,
    'activite', CASE WHEN moi = id OR visible THEN activite END,
    'activite_depuis', CASE WHEN activite IS NOT NULL AND (moi = id OR visible) THEN activite_depuis END,
    -- Hors ligne aussi, il trahirait une personne invisible qui le change.
    'statut', CASE WHEN moi = id OR visible THEN statut END,
    'vu_le', CASE WHEN moi = id OR proche THEN vu_le END
) AS json
FROM (
    SELECT *, proche AND connecte AND presence <> 'invisible' AS visible
    FROM (
        SELECT c.moi, u.*, EXISTS (
            SELECT 1 FROM proches p WHERE p.moi = c.moi AND p.autre = u.id
        ) AS proche
        FROM connus c JOIN utilisateurs u ON u.id = c.autre
    )
);

CREATE TEMP VIEW serveurs_json AS
SELECT id, json_object('id', id, 'nom', nom, 'image', json(image), 'ambiance', ambiance) AS json
FROM serveurs;

CREATE TEMP VIEW membres_json AS
SELECT serveur, utilisateur,
    json_object(
        'serveur', serveur, 'utilisateur', utilisateur, 'role', role, 'arrive_le', arrive_le
    ) AS json
FROM membres;

CREATE TEMP VIEW salons_json AS
SELECT id, serveur, position, json_object(
    'id', id, 'serveur', serveur, 'nom', nom, 'genre', json(genre), 'position', position,
    'categorie', categorie, 'places', places,
    'reserve_a', json(CASE WHEN prive THEN (
        SELECT json_group_array(utilisateur) FROM salons_reserves WHERE salon = salons.id
    ) END)
) AS json
FROM salons WHERE serveur IS NOT NULL;

CREATE TEMP VIEW categories_json AS
SELECT id, serveur, position,
    json_object('id', id, 'serveur', serveur, 'nom', nom, 'position', position) AS json
FROM categories;

CREATE TEMP VIEW invitations_json AS
SELECT code, serveur, json_object(
    'code', code, 'serveur', serveur, 'par', par,
    'utilisations_restantes', restantes, 'expire_le', expire_le
) AS json
FROM invitations
WHERE coalesce(restantes, 1) > 0
    AND coalesce(expire_le, 9e18) > unixepoch('subsec') * 1000;

CREATE TEMP VIEW conversations_json AS
SELECT a AS moi, salon, json_object('salon', salon, 'avec', b) AS json FROM conversations
UNION ALL SELECT b, salon, json_object('salon', salon, 'avec', a) FROM conversations;

CREATE TEMP VIEW relations_json AS
SELECT utilisateur, autre, json_object('avec', autre, 'etat', etat, 'depuis', depuis) AS json
FROM relations;

CREATE TEMP VIEW messages_json AS
SELECT m.id, m.salon, json_object(
    'id', m.id, 'salon', m.salon, 'auteur', m.auteur, 'texte', m.texte,
    -- Le type JSON d'un tableau se perd en sortant d'une sous-requête.
    'mentions', json((SELECT json_group_array(utilisateur) FROM mentions WHERE message = m.id)),
    'reponse_a', m.reponse_a,
    'pieces_jointes', json((
        SELECT json_group_array(json_object(
            'fichier', f.empreinte, 'nom', p.nom, 'type_mime', f.type_mime, 'octets', f.octets,
            'largeur', f.largeur, 'hauteur', f.hauteur, 'duree_ms', NULL
        ) ORDER BY p.rang)
        FROM pieces_jointes p JOIN fichiers f ON f.empreinte = p.fichier WHERE p.message = m.id
    )),
    'gif', json(m.gif),
    'autocollant', json((
        SELECT json_object('nom', m.autocollant_nom, 'fichier', empreinte, 'largeur', largeur, 'hauteur', hauteur)
        FROM fichiers WHERE empreinte = m.autocollant_fichier
    )),
    'reactions', json((
        SELECT json_group_array(json_object('symbole', symbole, 'par', json(par)) ORDER BY rang)
        FROM (
            SELECT symbole, json_group_array(utilisateur ORDER BY rowid) AS par, min(rowid) AS rang
            FROM reactions WHERE message = m.id GROUP BY symbole
        )
    )),
    'envoye_le', m.envoye_le, 'modifie_le', m.modifie_le, 'cle', m.cle,
    'epingle', json(iif(m.epingle, 'true', 'false'))
) AS json
FROM messages m;

CREATE TEMP VIEW lectures_json AS
SELECT a.utilisateur, a.salon, a.serveur, json_object(
    'salon', a.salon, 'dernier_lu', nullif(l.dernier_lu, 0),
    'non_lus', (
        SELECT count(*) FROM messages m
        WHERE m.salon = a.salon AND m.id > coalesce(l.dernier_lu, 0) AND m.auteur <> a.utilisateur
    ),
    'mentions', (
        SELECT count(*) FROM mentions n JOIN messages m ON m.id = n.message
        WHERE n.utilisateur = a.utilisateur AND m.salon = a.salon
            AND m.id > coalesce(l.dernier_lu, 0) AND m.auteur <> a.utilisateur
    )
) AS json
FROM acces a
LEFT JOIN lectures l ON l.salon = a.salon AND l.utilisateur = a.utilisateur;

CREATE TEMP VIEW reglages_json AS
SELECT utilisateur, serveur, salon, json_object(
    'cible', iif(serveur IS NULL,
        json_object('type', 'salon', 'id', salon), json_object('type', 'serveur', 'id', serveur)),
    'niveau', niveau, 'silence_jusqu_a', silence_jusqu_a,
    'ignorer_tous', json(iif(ignorer_tous, 'true', 'false'))
) AS json
FROM reglages;

CREATE TEMP VIEW sons_json AS
SELECT id, serveur, position, json_object(
    'id', id, 'serveur', serveur, 'nom', nom, 'icone', icone, 'couleur', couleur,
    'position', position, 'duree_ms', duree_ms, 'fichier', fichier, 'reaction', reaction,
    'ajoute_par', ajoute_par
) AS json
FROM sons;

CREATE TEMP VIEW autocollants_json AS
SELECT a.id, a.serveur, json_object(
    'id', a.id, 'serveur', a.serveur, 'nom', a.nom, 'fichier', a.fichier,
    'largeur', f.largeur, 'hauteur', f.hauteur, 'ajoute_par', a.ajoute_par
) AS json
FROM autocollants a JOIN fichiers f ON f.empreinte = a.fichier;

CREATE TEMP VIEW vocaux_json AS
SELECT v.utilisateur, v.salon, s.serveur, json_object(
    'salon', v.salon, 'utilisateur', v.utilisateur, 'depuis', v.depuis, 'etat', json(u.etat_vocal)
) AS json
FROM vocaux v JOIN salons s ON s.id = v.salon JOIN utilisateurs u ON u.id = v.utilisateur;

-- Conversations privées où l'on peut s'appeler : amis ou serveur en commun, sans blocage.
CREATE TEMP VIEW appels_permis AS
SELECT c.salon FROM conversations c
WHERE EXISTS (SELECT 1 FROM proches p WHERE p.moi = c.a AND p.autre = c.b)
    AND NOT EXISTS (
        SELECT 1 FROM relations r
        WHERE r.etat = 'bloque' AND (r.utilisateur, r.autre) IN ((c.a, c.b), (c.b, c.a))
    );

-- Qui a encore le droit d'être en vocal dans un salon ou une conversation.
CREATE TEMP VIEW droits_vocaux AS
SELECT a.utilisateur, a.salon
FROM acces a
JOIN salons s ON s.id = a.salon
JOIN utilisateurs u ON u.id = a.utilisateur AND u.vocal_session IS NOT NULL
WHERE json_extract(s.genre, '$.type') = 'vocal' OR s.id IN (SELECT salon FROM appels_permis);
