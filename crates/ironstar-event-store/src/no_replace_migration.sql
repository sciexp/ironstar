-- The triggers of the first script refuse UPDATE and DELETE. INSERT OR REPLACE gets past them: it
-- removes the event whose id, event_id or previous_id is given again, and fires neither.

-- Trigger: Prevent INSERT OR REPLACE from replacing an event
CREATE TRIGGER IF NOT EXISTS prevent_event_replace
BEFORE INSERT ON events
BEGIN
    SELECT RAISE(ABORT, 'Events are immutable: this id, event_id or previous_id is in the log')
    WHERE EXISTS(
        SELECT 1 FROM events
        WHERE id = NEW.id OR event_id = NEW.event_id OR previous_id = NEW.previous_id
    );
END;

-- Trigger: A new event is the last one. Whoever reads on from an id would miss it otherwise.
-- AFTER, since a trigger that runs BEFORE does not see the id that the database gives.
CREATE TRIGGER IF NOT EXISTS check_event_is_last
AFTER INSERT ON events
BEGIN
    SELECT RAISE(ABORT, 'The id of a new event must be above all others')
    WHERE NEW.id <= 0 OR EXISTS(SELECT 1 FROM events WHERE id > NEW.id);
END;

-- Trigger: final is 0 or 1. check_not_final takes any other value for an open stream.
CREATE TRIGGER IF NOT EXISTS check_final_is_yes_or_no
BEFORE INSERT ON events
WHEN NEW.final NOT IN (0, 1)
BEGIN
    SELECT RAISE(ABORT, 'final must be 0 or 1');
END;
