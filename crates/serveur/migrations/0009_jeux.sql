-- Depuis quand dure l'activité, en millisecondes. NULL : une ancienne application ne le dit pas.
ALTER TABLE utilisateurs ADD COLUMN activite_depuis INTEGER;
