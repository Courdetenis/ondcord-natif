-- Un GIF de KLIPY, en JSON comme dans le protocole. Seules ses adresses sont gardées.
ALTER TABLE messages ADD COLUMN gif TEXT;
