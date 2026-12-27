ALTER TABLE messages ADD COLUMN epingle INTEGER NOT NULL DEFAULT 0 CHECK (epingle IN (0, 1));
CREATE INDEX messages_epingles ON messages (salon) WHERE epingle;
