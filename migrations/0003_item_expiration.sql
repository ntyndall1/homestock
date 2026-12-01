-- Expiration is an optional calendar date shared by all units in an item record.
BEGIN;
ALTER TABLE item ADD COLUMN expires_on TEXT
  CHECK (expires_on IS NULL OR (length(expires_on) = 10 AND date(expires_on) = expires_on));
CREATE INDEX item_expires_on ON item(expires_on) WHERE expires_on IS NOT NULL;
PRAGMA user_version = 3;
COMMIT;
