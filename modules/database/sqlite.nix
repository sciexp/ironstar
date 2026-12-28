# SQLite itself and ironstar on the same files: one that sqlite3 made and an older ironstar
# used, and a copy that ironstar makes of it.
_: {
  perSystem =
    { pkgs, self', ... }:
    {
      checks.sqlite = pkgs.runCommand "ironstar-sqlite" { nativeBuildInputs = [ pkgs.sqlite ]; } ''
        # The first is what SQLite does by itself, and what the older ironstar left.
        for mode in delete wal; do
          mkdir $mode && cd $mode
          export IRONSTAR_DATABASE=$PWD/log.db
          {
            echo "PRAGMA journal_mode = $mode;"
            cat ${../../crates/ironstar-event-store/src/events_migration.sql} \
              ${../../crates/ironstar/src/infrastructure/unused_sessions.sql} \
              ${../../crates/ironstar-session-store/src/sessions_migration.sql}
            echo "CREATE TABLE _sqlx_migrations (version BIGINT PRIMARY KEY);"
            echo "INSERT INTO _sqlx_migrations VALUES (1), (2), (3);"
            echo "INSERT INTO events (event_id, aggregate_type, aggregate_id, event_type, payload)
              VALUES ('00000000-0000-4000-8000-000000000001', 'Todo', 'a', 'Created', '{\"text\": \"Grüße\"}');"
          } | sqlite3 -bail log.db
          events="SELECT id, event_id, aggregate_id, payload, created_at FROM events"
          sqlite3 log.db "$events" > before

          ${self'.packages.ironstar}/bin/ironstar copy copy.db

          test "$(sqlite3 copy.db "PRAGMA integrity_check")" = ok
          test -z "$(sqlite3 copy.db "PRAGMA foreign_key_check")"
          sqlite3 copy.db "$events" > after
          diff before after
          test "$(wc -l < after)" = 1
          # Its rules hold there too.
          if sqlite3 copy.db "DELETE FROM events"; then exit 1; fi
          # And the database itself, once ironstar has closed it.
          test "$(sqlite3 log.db "PRAGMA integrity_check")" = ok
          sqlite3 log.db "$events" | diff before -
          cd ..
        done
        touch $out
      '';
    };
}
