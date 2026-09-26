-- The language a person reads the console in. NULL = never chosen, and the console
-- opens in Korean.
ALTER TABLE users ADD COLUMN language VARCHAR(8);
ALTER TABLE users
    ADD CONSTRAINT users_language_check CHECK (language IS NULL OR language IN ('ko', 'en', 'zh'));
