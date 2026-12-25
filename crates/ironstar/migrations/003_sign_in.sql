-- The table of before was never used by the program.
DROP TABLE IF EXISTS sessions;

-- Which browser has which session. The session itself is in the log.
CREATE TABLE sessions (
    -- SHA-256 of the text in the browser's cookie
    hash TEXT PRIMARY KEY,
    session TEXT NOT NULL,
    -- The session of the sign-in server it came from
    there TEXT,
    -- Seconds since 1970
    ends INTEGER NOT NULL
) STRICT;

-- What was asked of the sign-in server, while somebody is there.
CREATE TABLE asked (
    state TEXT PRIMARY KEY,
    asked TEXT NOT NULL CHECK(json_valid(asked)),
    ends INTEGER NOT NULL
) STRICT;
