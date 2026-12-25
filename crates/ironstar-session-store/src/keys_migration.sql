-- When a key was used last, to the minute. The key itself is in the log.
CREATE TABLE keys_used (
    hash TEXT PRIMARY KEY,
    -- Seconds since 1970
    at INTEGER NOT NULL
) STRICT;
