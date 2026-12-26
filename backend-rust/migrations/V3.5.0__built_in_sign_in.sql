-- V3.5.0: Password sign-in inside the API, in place of Keycloak.
-- Adds two tables only. users.keycloak_sub stays, so the Keycloak sign-in of the
-- TypeScript backend still works on this database.

CREATE TABLE user_credentials (
    user_id UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    -- Argon2id, in the PHC string format. It includes the salt and the cost settings.
    password_hash TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE user_sessions (
    -- SHA-256 of the cookie value. A copy of this table cannot be used to sign in.
    token_hash BYTEA PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_user_sessions_user ON user_sessions(user_id);
