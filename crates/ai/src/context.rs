use std::collections::HashSet;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SchemaTable {
    pub schema: String,
    pub name: String,
    pub is_view: bool,
    pub columns: Vec<(String, String, bool)>,
    pub foreign_keys: Vec<(String, String, String)>,
}

fn words(text: &str) -> HashSet<String> {
    text.split(|character: char| !character.is_alphanumeric() && character != '_')
        .flat_map(|word| {
            let lower = word.to_lowercase();
            let mut variants = vec![lower.clone()];
            variants.extend(lower.split('_').filter(|part| part.len() > 2).map(str::to_string));
            variants
        })
        .filter(|word| word.len() > 1)
        .flat_map(|word| {
            let singular = word.strip_suffix("ies").map(|stem| format!("{stem}y")).or_else(|| word.strip_suffix('s').map(str::to_string));
            std::iter::once(word).chain(singular)
        })
        .collect()
}

pub fn rank_tables(names: &[(String, String)], prompt: &str, sql: &str, limit: usize) -> Vec<usize> {
    let prompt_words = words(prompt);
    let sql_lower = sql.to_lowercase();
    let mut scored: Vec<(usize, i32)> = names
        .iter()
        .enumerate()
        .map(|(index, (schema, name))| {
            let lower = name.to_lowercase();
            let table_words = words(name);
            let mut score = 0;
            if prompt_words.contains(&lower) || table_words.iter().any(|word| prompt_words.contains(word) && word == &lower) {
                score += 10;
            }
            score += 3 * table_words.intersection(&prompt_words).count() as i32;
            if prompt_words.iter().any(|word| word.len() >= 4 && (lower.contains(word.as_str()) || word.contains(lower.as_str()))) {
                score += 2;
            }
            let qualified = format!("{}.{}", schema.to_lowercase(), lower);
            if sql_lower.contains(&qualified)
                || sql_lower
                    .split(|character: char| !character.is_alphanumeric() && character != '_')
                    .any(|word| word == lower)
            {
                score += 20;
            }
            (index, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| names[a.0].1.len().cmp(&names[b.0].1.len())));
    let any_match = scored.first().is_some_and(|(_, score)| *score > 0);
    if !any_match {
        return (0..names.len().min(limit)).collect();
    }
    scored.into_iter().filter(|(_, score)| *score > 0).take(limit).map(|(index, _)| index).collect()
}

pub fn build_schema_context(tables: &[SchemaTable], other_tables: &[String], budget_chars: usize) -> String {
    let mut output = String::new();
    let mut shown = 0;
    for table in tables {
        let columns = table
            .columns
            .iter()
            .map(|(name, data_type, primary)| if *primary { format!("{name} {data_type} PK") } else { format!("{name} {data_type}") })
            .collect::<Vec<_>>()
            .join(", ");
        let kind = if table.is_view { "view" } else { "table" };
        let mut block = format!("{kind} {}.{} ({columns})\n", table.schema, table.name);
        for (columns, referenced_table, referenced_columns) in &table.foreign_keys {
            block.push_str(&format!("  FK ({columns}) -> {referenced_table} ({referenced_columns})\n"));
        }
        if output.len() + block.len() > budget_chars && shown > 0 {
            break;
        }
        output.push_str(&block);
        shown += 1;
    }
    let hidden = tables.len() - shown;
    if !other_tables.is_empty() || hidden > 0 {
        let mut names: Vec<&str> = tables[shown..].iter().map(|table| table.name.as_str()).collect();
        names.extend(other_tables.iter().map(String::as_str));
        let mut list = names.join(", ");
        if list.len() > budget_chars / 4 {
            list = list.chars().take(budget_chars / 4).collect::<String>() + ", …";
        }
        output.push_str(&format!("Other tables (columns not shown): {list}\n"));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<(String, String)> {
        ["users", "orders", "order_items", "products", "audit_log", "categories"]
            .iter()
            .map(|name| ("public".to_string(), name.to_string()))
            .collect()
    }

    #[test]
    fn ranks_tables_named_in_the_question() {
        let ranked = rank_tables(&names(), "top 5 users by total order value", "", 3);
        let all = names();
        let picked: Vec<&str> = ranked.iter().map(|index| all[*index].1.as_str()).collect();
        assert!(picked.contains(&"users"), "{picked:?}");
        assert!(picked.contains(&"orders"), "{picked:?}");
        let ranked = rank_tables(&names(), "which category has most products", "", 2);
        let picked: Vec<String> = ranked.iter().map(|index| names()[*index].1.clone()).collect();
        assert!(picked.contains(&"categories".to_string()) && picked.contains(&"products".to_string()), "{picked:?}");
    }

    #[test]
    fn tables_in_the_current_sql_win_and_unmatched_questions_fall_back() {
        let ranked = rank_tables(&names(), "speed this up", "SELECT * FROM audit_log WHERE id = 1", 1);
        assert_eq!(names()[ranked[0]].1, "audit_log");
        assert_eq!(rank_tables(&names(), "hello", "", 4), vec![0, 1, 2, 3]);
    }

    #[test]
    fn context_respects_the_budget() {
        let table = |name: &str| SchemaTable {
            schema: "public".into(),
            name: name.into(),
            is_view: false,
            columns: vec![("id".into(), "integer".into(), true), ("user_id".into(), "integer".into(), false)],
            foreign_keys: vec![("user_id".into(), "public.users".into(), "id".into())],
        };
        let tables = vec![table("orders"), table("payments"), table("refunds")];
        let context = build_schema_context(&tables, &["audit_log".into()], 140);
        assert!(context.starts_with("table public.orders (id integer PK, user_id integer)\n  FK (user_id) -> public.users (id)\n"));
        assert!(!context.contains("table public.refunds"));
        assert!(context.contains("Other tables (columns not shown):"));
        assert!(context.contains("audit_log"));
    }
}
