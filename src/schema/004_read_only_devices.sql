-- Migration 4: tokens that can only read.
--
-- 1 refuses every change with the token of this device. Tokens from before can
-- do everything, as they always could.
ALTER TABLE devices ADD COLUMN read_only INTEGER NOT NULL DEFAULT 0 CHECK (read_only IN (0, 1));
