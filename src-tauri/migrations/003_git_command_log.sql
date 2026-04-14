CREATE TABLE IF NOT EXISTS git_command_log (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  command TEXT NOT NULL,
  user_name TEXT NOT NULL,
  run_at_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_git_command_log_run_at
  ON git_command_log(run_at_ms DESC);
