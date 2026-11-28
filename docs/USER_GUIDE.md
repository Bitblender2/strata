# Strata user guide

Strata is a desktop database manager for PostgreSQL, MySQL and SQLite. This guide covers everyday use. To build Strata from source, see the [README](../README.md).

## First steps

The welcome screen has a **Getting started** checklist: add a connection, connect, run a query and, optionally, set up Ciel. Each unfinished step opens the right screen when you click it. Click **Hide** to remove the checklist.

## Connections

Press **⌘N**, or click **+** in the sidebar, to add a connection.

- **PostgreSQL / MySQL**: host, port, user, password and an optional default database. Press **Test** before saving.
- **SQLite**: choose a database file.
- **SSL**: pick a mode. *Verify CA* and *Verify full* check the server certificate against the CA file you choose. Client certificates are supported.
- **SSH tunnel**: reach a database that is only visible from a server you can SSH into. Strata runs your system `ssh`, so your keys, agent and `~/.ssh/config` all work. Password-only SSH logins are not supported.
- **Read-only** blocks any statement that changes data. **Production** asks before destructive statements and never lets the AI change data.
- **AI access** sets what Ciel may do with this connection: Off, Schema only, Read data, or Propose changes.

Passwords are stored in the system keychain (Keychain on macOS, Credential Manager on Windows, Secret Service on Linux), never in Strata's own files.

## Browsing data

Expand a connection in the sidebar and click a table. The table tab opens on **Data**, with **Columns**, **Indexes** and **Foreign Keys** tabs next to it.

- Search all columns from the search box, or build filters. Filter values are always sent as bound parameters.
- Click a column header to sort. Drag a header edge to resize it, and right-click a header to hide a column.
- Double-click a cell to edit it. Changes stay pending until you press **Save**, and **Discard** throws them away.
- Copy cells or rows as TSV, CSV, JSON or `INSERT` statements. Import CSV or JSON from the table's menu.
- Click a foreign-key value to open the row it points to.

## SQL editor

Press **⌘T** for a query tab and pick a connection and a database at the top.

| Action | Shortcut |
|---|---|
| Run the statement at the cursor | ⌘↵ |
| Run everything | ⇧⌘↵ |
| Cancel the running query | ⌘. |
| Explain / Explain Analyze | ⌘E / ⇧⌘E |
| Format SQL | ⇧⌘F |
| Toggle comment | ⌘/ |
| Save query | ⌘S |
| Ask Ciel | ⌘K |

Each statement gets its own result tab. **Explain** and **Analyze** show the query plan as a tree. With manual commit on, you commit or roll back yourself.

Past queries are in **Query History** (⌘Y), together with saved queries.

## Ciel, the AI assistant

Open **AI Settings** from the Strata menu or the command palette (⇧⌘P). Choose a provider (OpenAI, OpenRouter, Groq, Together, Azure OpenAI, Ollama, LM Studio or a custom URL), a model, and an API key if the provider needs one. Keys go into the system keychain.

In a query tab, press **⌘K** and ask a question in plain language. If the connection's AI access is *Read data* or higher, Ciel can run read-only queries and shows their results as tables. With *Propose changes*, Ciel can suggest a change; Strata does a dry run first, shows how many rows it would touch, and runs it only after you approve.

## Other tools

- **Server monitor** (right-click a connection): running queries, which you can cancel, plus server statistics. **Users & Roles** lists accounts and their privileges.
- **ER diagram** (right-click a database or schema): tables and their relations. Drag tables to arrange them.
- **Back up / Restore** (right-click a database) uses `pg_dump`/`psql` or `mysqldump`/`mysql` if they are installed. SQLite is backed up directly.

## Keyboard shortcuts

Open **Keyboard Shortcuts** with ⇧⌘/ to see every binding. Press **Edit keymap.toml** to add your own:

```toml
[[binding]]
keys = "cmd-r"
action = "strata::NewQueryTab"

[[binding]]
keys = "cmd-enter"
action = "sql_editor::RunAll"
context = "SqlEditor"
```

Your bindings are added after the defaults, so they win when both match. Press **Reload** after saving the file. Any problem, such as an unknown action, is listed at the top of the tab.

## Settings and files

**Settings…** (⌘,) opens `settings.toml`. It holds the theme, fonts, zoom, the query row limit, destructive-query confirmation, AI options and `check_for_updates`.

| What | macOS | Linux | Windows |
|---|---|---|---|
| Settings, keymap, app database | `~/Library/Application Support/Strata` | `~/.config/Strata` | `%APPDATA%\Strata` |
| Logs | `~/Library/Logs/Strata` | `~/.config/Strata/logs` | `%APPDATA%\Strata\logs` |
| Crash reports | `crashes/` in the settings folder | same | same |

Set `STRATA_HOME` to keep all of these in one folder of your choice.

## Tabs, updates and crash reports

- When you reopen Strata, it restores the query tabs you had open, with their SQL, connection and database.
- At launch, Strata checks GitHub for a newer release and shows a notice if there is one. Nothing is downloaded or installed for you. To turn the check off, set `check_for_updates = false`.
- If Strata crashes, it writes a report on your computer. On the next launch a notice offers to show it to you. Reports are never uploaded; attach one to a GitHub issue if you want to report the crash.

## Using Strata's tools from other AI apps

`strata mcp --connection "<name>" [--database <db>]` runs a Model Context Protocol server with read-only tools for one saved connection. See the README for a configuration example.
