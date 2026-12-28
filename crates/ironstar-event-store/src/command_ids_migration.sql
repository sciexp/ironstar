-- The events of one command are found by its idempotency key, which stands in command_id.
-- Most events have none, and those are left out of the index.
CREATE INDEX IF NOT EXISTS idx_events_command ON events(command_id) WHERE command_id IS NOT NULL;
