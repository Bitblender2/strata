use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlanNode {
    pub label: String,
    pub details: Vec<(String, String)>,
    pub cost: Option<f64>,
    pub rows: Option<f64>,
    pub actual_rows: Option<f64>,
    pub actual_ms: Option<f64>,
    pub children: Vec<PlanNode>,
}

impl PlanNode {
    pub fn flatten(&self) -> Vec<(usize, &PlanNode)> {
        let mut out = Vec::new();
        self.collect(0, &mut out);
        out
    }

    fn collect<'a>(&'a self, depth: usize, out: &mut Vec<(usize, &'a PlanNode)>) {
        out.push((depth, self));
        for child in &self.children {
            child.collect(depth + 1, out);
        }
    }

    pub fn max_cost(&self) -> f64 {
        self.flatten().iter().filter_map(|(_, node)| node.cost).fold(0., f64::max)
    }
}

fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Array(items) if items.iter().all(|item| !item.is_object() && !item.is_array()) => {
            Some(items.iter().filter_map(scalar).collect::<Vec<_>>().join(", "))
        }
        _ => None,
    }
}

const POSTGRES_DETAILS: &[&str] = &[
    "Join Type",
    "Index Cond",
    "Recheck Cond",
    "Hash Cond",
    "Merge Cond",
    "Filter",
    "Rows Removed by Filter",
    "Sort Key",
    "Sort Method",
    "Group Key",
    "Strategy",
    "Output",
];

fn postgres_node(plan: &Value) -> PlanNode {
    let node_type = plan.get("Node Type").and_then(Value::as_str).unwrap_or("Node");
    let target = plan
        .get("Relation Name")
        .and_then(Value::as_str)
        .map(|relation| match plan.get("Alias").and_then(Value::as_str) {
            Some(alias) if alias != relation => format!(" on {relation} {alias}"),
            _ => format!(" on {relation}"),
        })
        .or_else(|| plan.get("Index Name").and_then(Value::as_str).map(|index| format!(" using {index}")))
        .unwrap_or_default();
    let loops = number(plan.get("Actual Loops")).unwrap_or(1.);
    PlanNode {
        label: format!("{node_type}{target}"),
        details: POSTGRES_DETAILS
            .iter()
            .filter_map(|key| plan.get(*key).and_then(scalar).map(|value| (key.to_string(), value)))
            .collect(),
        cost: number(plan.get("Total Cost")),
        rows: number(plan.get("Plan Rows")),
        actual_rows: number(plan.get("Actual Rows")),
        actual_ms: number(plan.get("Actual Total Time")).map(|time| time * loops),
        children: plan
            .get("Plans")
            .and_then(Value::as_array)
            .map(|plans| plans.iter().map(postgres_node).collect())
            .unwrap_or_default(),
    }
}

fn mysql_node(key: &str, value: &Value) -> Option<PlanNode> {
    match value {
        Value::Object(map) => {
            let cost_info = map.get("cost_info");
            let cost = number(cost_info.and_then(|info| info.get("query_cost")))
                .or_else(|| number(cost_info.and_then(|info| info.get("prefix_cost"))))
                .or_else(|| number(cost_info.and_then(|info| info.get("read_cost"))));
            let label = match (map.get("table_name").and_then(Value::as_str), map.get("access_type").and_then(Value::as_str)) {
                (Some(table), Some(access)) => format!("{table} ({access})"),
                (Some(table), None) => table.to_string(),
                _ => key.replace('_', " "),
            };
            let mut node = PlanNode {
                label,
                cost,
                rows: number(map.get("rows_examined_per_scan")).or_else(|| number(map.get("rows_produced_per_join"))),
                ..PlanNode::default()
            };
            for (field, inner) in map {
                if field == "cost_info" {
                    continue;
                }
                match inner {
                    Value::Object(_) => node.children.extend(mysql_node(field, inner)),
                    Value::Array(items) if items.iter().any(Value::is_object) => {
                        for item in items {
                            node.children.extend(mysql_node(field, item));
                        }
                    }
                    other => {
                        if let Some(text) = scalar(other).filter(|_| !matches!(field.as_str(), "table_name" | "access_type" | "select_id")) {
                            node.details.push((field.replace('_', " "), text));
                        }
                    }
                }
            }
            if node.children.len() == 1 && node.details.is_empty() && node.cost.is_none() && node.label == key.replace('_', " ") {
                return node.children.pop();
            }
            Some(node)
        }
        _ => None,
    }
}

pub fn parse_postgres(json: &str) -> Option<PlanNode> {
    let value: Value = serde_json::from_str(json).ok()?;
    let root = value.as_array()?.first()?;
    let mut node = postgres_node(root.get("Plan")?);
    if let Some(time) = number(root.get("Execution Time")) {
        node.details.insert(0, ("Execution Time".into(), format!("{time:.3} ms")));
    }
    if let Some(time) = number(root.get("Planning Time")) {
        node.details.insert(0, ("Planning Time".into(), format!("{time:.3} ms")));
    }
    Some(node)
}

const MYSQL_V2_SKIP: &[&str] = &[
    "operation",
    "inputs",
    "estimated_rows",
    "estimated_total_cost",
    "estimated_first_row_cost",
    "actual_rows",
    "actual_last_row_ms",
    "actual_first_row_ms",
    "actual_loops",
    "used_columns",
    "covering",
    "schema_name",
    "access_type",
];

fn mysql_v2_node(value: &Value) -> PlanNode {
    let loops = number(value.get("actual_loops")).unwrap_or(1.);
    let mut children: Vec<PlanNode> = value
        .get("inputs")
        .and_then(Value::as_array)
        .map(|inputs| inputs.iter().map(mysql_v2_node).collect())
        .unwrap_or_default();
    if let Some(subqueries) = value.get("subqueries").and_then(Value::as_array) {
        children.extend(subqueries.iter().map(|subquery| mysql_v2_node(subquery.get("query_plan").unwrap_or(subquery))));
    }
    PlanNode {
        label: value.get("operation").and_then(Value::as_str).unwrap_or("Step").to_string(),
        details: value
            .as_object()
            .map(|map| {
                map.iter()
                    .filter(|(key, _)| !MYSQL_V2_SKIP.contains(&key.as_str()) && key.as_str() != "subqueries")
                    .filter_map(|(key, inner)| scalar(inner).map(|text| (key.replace('_', " "), text)))
                    .collect()
            })
            .unwrap_or_default(),
        cost: number(value.get("estimated_total_cost")),
        rows: number(value.get("estimated_rows")),
        actual_rows: number(value.get("actual_rows")),
        actual_ms: number(value.get("actual_last_row_ms")).map(|time| time * loops),
        children,
    }
}

pub fn parse_mysql(json: &str) -> Option<PlanNode> {
    let value: Value = serde_json::from_str(json).ok()?;
    if let Some(plan) = value.get("query_plan") {
        return Some(mysql_v2_node(plan));
    }
    let block = value.get("query_block").unwrap_or(&value);
    let mut node = mysql_node("query_block", block)?;
    node.label = "Query".into();
    Some(node)
}

pub fn parse_sqlite(rows: &[Vec<Option<String>>]) -> Option<PlanNode> {
    let mut nodes: Vec<(i64, i64, PlanNode)> = rows
        .iter()
        .filter_map(|row| {
            let id = row.first()?.as_deref()?.parse().ok()?;
            let parent = row.get(1)?.as_deref()?.parse().ok()?;
            let detail = row.get(3).cloned().flatten().unwrap_or_default();
            Some((id, parent, PlanNode { label: detail, ..PlanNode::default() }))
        })
        .collect();
    if nodes.is_empty() {
        return None;
    }
    let mut root = PlanNode {
        label: "Query".into(),
        ..PlanNode::default()
    };
    while let Some(index) = nodes.iter().rposition(|(id, _, _)| !nodes.iter().any(|(_, parent, _)| parent == id)) {
        let (_, parent, node) = nodes.remove(index);
        match nodes.iter_mut().find(|(id, _, _)| *id == parent) {
            Some((_, _, parent_node)) => parent_node.children.insert(0, node),
            None => root.children.insert(0, node),
        }
    }
    Some(root)
}

pub fn parse_text(text: &str) -> PlanNode {
    let mut root = PlanNode {
        label: "Query".into(),
        ..PlanNode::default()
    };
    let mut stack: Vec<(usize, Vec<usize>)> = Vec::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let indent = line.len() - line.trim_start_matches([' ', '-', '>']).len();
        let label = line.trim().trim_start_matches("-> ").to_string();
        while stack.last().is_some_and(|(level, _)| *level >= indent) {
            stack.pop();
        }
        let path: Vec<usize> = stack.last().map(|(_, path)| path.clone()).unwrap_or_default();
        let mut parent = &mut root;
        for index in &path {
            parent = &mut parent.children[*index];
        }
        parent.children.push(PlanNode { label, ..PlanNode::default() });
        let mut child_path = path;
        child_path.push(parent.children.len() - 1);
        stack.push((indent, child_path));
    }
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_postgres_analyze_plan() {
        let json = r#"[{"Plan": {"Node Type": "Hash Join", "Join Type": "Inner", "Total Cost": 120.5, "Plan Rows": 10,
            "Actual Rows": 8, "Actual Total Time": 1.25, "Actual Loops": 1, "Hash Cond": "(o.uid = u.id)",
            "Plans": [{"Node Type": "Seq Scan", "Relation Name": "orders", "Alias": "o", "Total Cost": 80.0, "Plan Rows": 1000},
                      {"Node Type": "Index Scan", "Relation Name": "users", "Index Name": "users_pkey", "Total Cost": 8.3, "Plan Rows": 1}]},
            "Planning Time": 0.2, "Execution Time": 1.4}]"#;
        let plan = parse_postgres(json).unwrap();
        assert_eq!(plan.label, "Hash Join");
        assert_eq!(plan.cost, Some(120.5));
        assert_eq!(plan.actual_ms, Some(1.25));
        assert_eq!(plan.details[0].0, "Planning Time");
        assert_eq!(plan.children[0].label, "Seq Scan on orders o");
        assert_eq!(plan.children[1].label, "Index Scan on users");
        assert_eq!(plan.flatten().len(), 3);
        assert_eq!(plan.max_cost(), 120.5);
    }

    #[test]
    fn parses_a_mysql_json_plan() {
        let json = r#"{"query_block": {"select_id": 1, "cost_info": {"query_cost": "4.25"},
            "nested_loop": [{"table": {"table_name": "u", "access_type": "ALL", "rows_examined_per_scan": 12, "cost_info": {"read_cost": "1.0"}}},
                            {"table": {"table_name": "o", "access_type": "ref", "key": "idx_user", "rows_examined_per_scan": 2}}]}}"#;
        let plan = parse_mysql(json).unwrap();
        assert_eq!(plan.label, "Query");
        assert_eq!(plan.cost, Some(4.25));
        let labels: Vec<&str> = plan.flatten().iter().map(|(_, node)| node.label.as_str()).collect();
        assert!(labels.contains(&"u (ALL)") && labels.contains(&"o (ref)"), "{labels:?}");
    }

    #[test]
    fn parses_a_mysql_v2_plan() {
        let json = r#"{"query": "select ...", "query_plan": {"operation": "Nested loop inner join", "join_type": "inner join",
            "estimated_rows": 8.4, "estimated_total_cost": 3.56,
            "inputs": [{"operation": "Covering index scan on u using PRIMARY", "table_name": "user", "index_name": "PRIMARY",
                        "estimated_rows": 7.0, "estimated_total_cost": 0.95},
                       {"operation": "Covering index lookup on d using User", "table_name": "db", "lookup_condition": "User = u.User",
                        "estimated_rows": 1.2, "estimated_total_cost": 0.27}]}}"#;
        let plan = parse_mysql(json).unwrap();
        assert_eq!(plan.label, "Nested loop inner join");
        assert_eq!(plan.cost, Some(3.56));
        assert_eq!(plan.children.len(), 2);
        assert_eq!(plan.children[0].label, "Covering index scan on u using PRIMARY");
        assert!(plan.children[1].details.iter().any(|(key, value)| key == "lookup condition" && value == "User = u.User"));
    }

    #[test]
    fn builds_sqlite_and_text_trees() {
        let rows = vec![
            vec![Some("2".into()), Some("0".into()), Some("0".into()), Some("SCAN books".into())],
            vec![Some("5".into()), Some("0".into()), Some("0".into()), Some("SEARCH authors USING INTEGER PRIMARY KEY".into())],
        ];
        let plan = parse_sqlite(&rows).unwrap();
        assert_eq!(plan.children.len(), 2);
        assert_eq!(plan.children[0].label, "SCAN books");

        let text = "-> Nested loop inner join  (cost=2.5 rows=3)\n    -> Table scan on u  (cost=0.5 rows=3)\n    -> Index lookup on o  (cost=0.3 rows=1)";
        let tree = parse_text(text);
        assert_eq!(tree.children.len(), 1);
        assert_eq!(tree.children[0].children.len(), 2);
        assert_eq!(tree.children[0].children[1].label, "Index lookup on o  (cost=0.3 rows=1)");
    }
}
