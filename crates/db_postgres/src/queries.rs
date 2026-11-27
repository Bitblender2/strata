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
            con.confrelid::regclass::text, \
            COALESCE((SELECT string_agg(a.attname::text, ', ' ORDER BY k.ord) \
             FROM unnest(con.confkey) WITH ORDINALITY AS k(attnum, ord) \
             JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.attnum), '') \
     FROM pg_constraint con WHERE con.conrelid = $1 AND con.contype = 'f' ORDER BY con.conname";

pub const ESTIMATED_ROWS: &str = "SELECT CASE WHEN reltuples < 0 THEN NULL ELSE reltuples::bigint END \
     FROM pg_class WHERE oid = $1";
