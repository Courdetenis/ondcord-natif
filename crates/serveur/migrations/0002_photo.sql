-- Remplace le bonhomme comme avatar.
ALTER TABLE utilisateurs ADD COLUMN photo TEXT REFERENCES fichiers (empreinte);
CREATE INDEX utilisateurs_photo ON utilisateurs (photo) WHERE photo IS NOT NULL;
