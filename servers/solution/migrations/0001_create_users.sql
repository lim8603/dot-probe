-- data_model.md §2.1 — users
-- BR-SOL-05: logical delete (state -> Deleted); same id cannot be re-registered.
-- BR-SOL-06: failed_login_count / locked_until back the account-lock rule.
CREATE TABLE users (
    id                 UUID         PRIMARY KEY DEFAULT gen_random_uuid(),
    username           VARCHAR(100) NOT NULL,
    password_hash      VARCHAR(255) NOT NULL,
    role               VARCHAR(20)  NOT NULL,
    state              VARCHAR(20)  NOT NULL DEFAULT 'Active',
    failed_login_count INT          NOT NULL DEFAULT 0,
    locked_until       TIMESTAMPTZ,
    created_at         TIMESTAMPTZ  NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ  NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX idx_users_username ON users (username);
CREATE INDEX idx_users_state ON users (state);
