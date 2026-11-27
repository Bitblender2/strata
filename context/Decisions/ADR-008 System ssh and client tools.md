---
type: adr
status: accepted
tags: [adr, net]
---
# ADR-008: System ssh for tunnels, client tools for backups

**Context:** SSH tunnels and dump/restore are mature, security-sensitive features. Rust SSH libraries add many crates and still miss what users already configured (agent, `~/.ssh/config` aliases, ProxyJump, hardware keys). Re-implementing `pg_dump` / `mysqldump` is out of scope.

**Decision:**
- [[SSH Tunnel]] (`crates/net`) spawns the system `ssh -N -L 127.0.0.1:<free port>:<db host>:<db port>` with `BatchMode=yes`, `ExitOnForwardFailure=yes`, `StrictHostKeyChecking=accept-new`, and waits until the local port accepts connections or ssh exits (its stderr becomes the error). The tunnel lives as long as the connection; dropping it kills ssh.
- Key/agent authentication only; password-only SSH logins are not supported.
- [[Backup & Restore]] runs `pg_dump` / `pg_restore` / `psql` and `mysqldump` / `mysql`, found on PATH or in common install folders (`/Library/PostgreSQL/*/bin`, Homebrew, Postgres.app). Passwords go through `PGPASSWORD` / `MYSQL_PWD` environment variables, never command arguments. SQLite backups use `VACUUM INTO`.
- Backups through an SSH tunnel use the tunnel's local port.

**Consequences:** Works with users' existing SSH setup and tools on day one; Windows needs OpenSSH (built in since Windows 10). Users without the client tools get a clear message suggesting `brew install libpq` / `mysql-client`.

Back to [[Decision Log]]
