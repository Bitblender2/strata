pub const SERVER_VERSION: &str = "SELECT version()";

pub const DATABASES: &str = "SELECT datname::text FROM pg_database \
     WHERE datallowconn AND NOT datistemplate ORDER BY datname";

pub const SCHEMAS: &str = "SELECT nspname::text FROM pg_namespace \
     WHERE nspname NOT LIKE 'pg\\_%' AND nspname <> 'information_schema' ORDER BY nspname";

pub const OBJECTS: &str = "SELECT c.relname::text, c.relkind::text, NULL::text \
     FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = $1 AND c.relkind IN ('r', 'p', 'v', 'm', 'f') AND NOT c.relispartition \
     UNION ALL \
     SELECT p.proname::text, CASE p.prokind WHEN 'p' THEN 'pr' ELSE 'fn' END, \
            pg_get_function_identity_arguments(p.oid)::text \
     FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace \
     WHERE n.nspname = $1 AND p.prokind IN ('f', 'p') \
     ORDER BY 1";

pub const RELATION_OID: &str = "SELECT c.oid FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
     WHERE n.nspname = $1 AND c.relname = $2";

pub const COLUMNS: &str = "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod)::text, NOT a.attnotnull, \
            pg_get_expr(d.adbin, d.adrelid)::text, \
            EXISTS (SELECT 1 FROM pg_index i WHERE i.indrelid = a.attrelid AND i.indisprimary \
                    AND a.attnum = ANY (i.indkey)), \
            CASE WHEN a.attidentity IN ('a', 'd') THEN 'identity' \
                 WHEN a.attgenerated = 's' THEN 'generated' END::text \
     FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
     WHERE a.attrelid = $1 AND a.attnum > 0 AND NOT a.attisdropped \
     ORDER BY a.attnum";

pub const INDEXES: &str = "SELECT ic.relname::text, \
            COALESCE((SELECT string_agg(pg_get_indexdef(i.indexrelid, k.n, true), ', ' ORDER BY k.n) \
                      FROM generate_series(1, i.indnkeyatts) AS k(n)), ''), \
            i.indisunique, i.indisprimary \
     FROM pg_index i JOIN pg_class ic ON ic.oid = i.indexrelid \
     WHERE i.indrelid = $1 ORDER BY i.indisprimary DESC, ic.relname";

pub const FOREIGN_KEYS: &str = "SELECT con.conname::text, \
            COALESCE((SELECT string_agg(a.attname::text, ', ' ORDER BY k.ord) \
             FROM unnest(con.conkey) WITH ORDINALITY AS k(attnum, ord) \
             JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.attnum), ''), \
            rn.nspname::text, rc.relname::text, \
            COALESCE((SELECT string_agg(a.attname::text, ', ' ORDER BY k.ord) \
             FROM unnest(con.confkey) WITH ORDINALITY AS k(attnum, ord) \
             JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.attnum), '') \
     FROM pg_constraint con \
     JOIN pg_class rc ON rc.oid = con.confrelid JOIN pg_namespace rn ON rn.oid = rc.relnamespace \
     WHERE con.conrelid = $1 AND con.contype = 'f' ORDER BY con.conname";

pub const TRIGGERS: &str = "SELECT t.tgname::text, pg_get_triggerdef(t.oid, true)::text FROM pg_trigger t \
     WHERE t.tgrelid = $1 AND NOT t.tgisinternal ORDER BY t.tgname";

pub const RELATION_KIND: &str = "SELECT relkind::text FROM pg_class WHERE oid = $1";

pub const VIEW_DEFINITION: &str = "SELECT pg_get_viewdef($1::oid, true)::text";

pub const CONSTRAINTS: &str = "SELECT conname::text, pg_get_constraintdef(oid, true)::text FROM pg_constraint \
     WHERE conrelid = $1 AND contype IN ('p', 'u', 'c', 'f', 'x') \
     ORDER BY CASE contype WHEN 'p' THEN 0 WHEN 'u' THEN 1 WHEN 'c' THEN 2 WHEN 'f' THEN 3 ELSE 4 END, conname";

pub const STANDALONE_INDEXES: &str = "SELECT pg_get_indexdef(i.indexrelid)::text FROM pg_index i \
     WHERE i.indrelid = $1 AND NOT EXISTS (SELECT 1 FROM pg_constraint c WHERE c.conindid = i.indexrelid) \
     ORDER BY 1";

pub const ESTIMATED_ROWS: &str = "SELECT CASE WHEN reltuples < 0 THEN NULL ELSE reltuples::bigint END \
     FROM pg_class WHERE oid = $1";

pub const ACTIVITY: &str = "SELECT pid::text AS pid, usename::text AS \"user\", datname::text AS database, \
            application_name::text AS application, COALESCE(client_addr::text, 'local') AS client, \
            state::text AS state, (wait_event_type || ': ' || wait_event)::text AS waiting, \
            to_char(now() - query_start, 'HH24:MI:SS')::text AS running_for, left(query, 500)::text AS query \
     FROM pg_stat_activity WHERE backend_type = 'client backend' \
     ORDER BY state = 'active' DESC, query_start NULLS LAST";

pub const LOCK_WAITS: &str = "SELECT blocked.pid::text AS blocked_pid, blocked.usename::text AS blocked_user, \
            blocking.pid::text AS blocking_pid, blocking.usename::text AS blocking_user, \
            to_char(now() - blocked.query_start, 'HH24:MI:SS')::text AS waiting_for, \
            left(blocked.query, 200)::text AS blocked_query, left(blocking.query, 200)::text AS blocking_query \
     FROM pg_stat_activity blocked \
     JOIN LATERAL unnest(pg_blocking_pids(blocked.pid)) AS waits(pid) ON true \
     JOIN pg_stat_activity blocking ON blocking.pid = waits.pid";

pub const ROLES: &str = "SELECT r.rolname::text AS role, r.rolsuper::text AS superuser, r.rolcanlogin::text AS can_login, \
            r.rolcreatedb::text AS create_db, r.rolcreaterole::text AS create_role, \
            r.rolreplication::text AS replication, r.rolconnlimit::text AS connection_limit, \
            COALESCE(r.rolvaliduntil::text, '') AS valid_until, \
            COALESCE((SELECT string_agg(g.rolname, ', ' ORDER BY g.rolname) FROM pg_auth_members m \
                      JOIN pg_roles g ON g.oid = m.roleid WHERE m.member = r.oid), '') AS member_of \
     FROM pg_roles r WHERE r.rolname NOT LIKE 'pg\\_%' ORDER BY r.rolname";

pub const ROLE_GRANTS: &str = "SELECT (table_schema || '.' || table_name || ': ' || \
            string_agg(privilege_type, ', ' ORDER BY privilege_type))::text \
     FROM information_schema.role_table_grants WHERE grantee = $1 \
     GROUP BY table_schema, table_name ORDER BY table_schema, table_name LIMIT 1000";

pub const ROLE_DATABASE_GRANTS: &str = "SELECT (d.datname || ': ' || \
            concat_ws(', ', CASE WHEN has_database_privilege($1, d.datname, 'CONNECT') THEN 'CONNECT' END, \
                            CASE WHEN has_database_privilege($1, d.datname, 'CREATE') THEN 'CREATE' END, \
                            CASE WHEN has_database_privilege($1, d.datname, 'TEMP') THEN 'TEMP' END))::text \
     FROM pg_database d WHERE d.datallowconn AND NOT d.datistemplate ORDER BY d.datname";
