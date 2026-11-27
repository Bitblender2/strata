use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const CARD_WIDTH: f32 = 230.;
pub const HEADER_HEIGHT: f32 = 30.;
pub const ROW_HEIGHT: f32 = 20.;
pub const MAX_VISIBLE_COLUMNS: usize = 14;
pub const GAP_X: f32 = 90.;
pub const GAP_Y: f32 = 50.;
pub const MARGIN: f32 = 40.;

#[derive(Clone, Debug, PartialEq)]
pub struct DiagramColumn {
    pub name: String,
    pub data_type: String,
    pub primary: bool,
    pub foreign: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiagramTable {
    pub name: String,
    pub columns: Vec<DiagramColumn>,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramEdge {
    pub from_table: usize,
    pub from_column: String,
    pub to_table: usize,
    pub to_column: String,
}

impl DiagramTable {
    pub fn visible_columns(&self) -> usize {
        self.columns.len().min(MAX_VISIBLE_COLUMNS)
    }

    pub fn height(&self) -> f32 {
        let overflow = if self.columns.len() > MAX_VISIBLE_COLUMNS { 1 } else { 0 };
        HEADER_HEIGHT + (self.visible_columns() + overflow) as f32 * ROW_HEIGHT + 6.
    }

    pub fn column_y(&self, column: &str) -> f32 {
        let index = self
            .columns
            .iter()
            .position(|candidate| candidate.name == column)
            .filter(|index| *index < MAX_VISIBLE_COLUMNS)
            .unwrap_or(0);
        self.y + HEADER_HEIGHT + index as f32 * ROW_HEIGHT + ROW_HEIGHT / 2.
    }
}

pub fn arrange(tables: &mut [DiagramTable], edges: &[DiagramEdge]) {
    let count = tables.len();
    if count == 0 {
        return;
    }
    let mut neighbours: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for edge in edges.iter().filter(|edge| edge.from_table != edge.to_table) {
        neighbours.entry(edge.from_table).or_default().insert(edge.to_table);
        neighbours.entry(edge.to_table).or_default().insert(edge.from_table);
    }
    let degree = |index: usize| neighbours.get(&index).map_or(0, BTreeSet::len);
    let mut starts: Vec<usize> = (0..count).collect();
    starts.sort_by(|a, b| degree(*b).cmp(&degree(*a)).then_with(|| tables[*a].name.cmp(&tables[*b].name)));
    let mut order = Vec::with_capacity(count);
    let mut seen = vec![false; count];
    for start in starts {
        if seen[start] {
            continue;
        }
        let mut queue = VecDeque::from([start]);
        seen[start] = true;
        while let Some(index) = queue.pop_front() {
            order.push(index);
            if let Some(next) = neighbours.get(&index) {
                let mut next: Vec<usize> = next.iter().copied().filter(|candidate| !seen[*candidate]).collect();
                next.sort_by_key(|candidate| std::cmp::Reverse(degree(*candidate)));
                for candidate in next {
                    seen[candidate] = true;
                    queue.push_back(candidate);
                }
            }
        }
    }
    let columns = (count as f32).sqrt().ceil().max(1.) as usize;
    let mut column_heights = vec![MARGIN; columns];
    for (position, index) in order.into_iter().enumerate() {
        let column = position % columns;
        tables[index].x = MARGIN + column as f32 * (CARD_WIDTH + GAP_X);
        tables[index].y = column_heights[column];
        column_heights[column] += tables[index].height() + GAP_Y;
    }
}

pub fn canvas_size(tables: &[DiagramTable]) -> (f32, f32) {
    let width = tables.iter().map(|table| table.x + CARD_WIDTH).fold(0., f32::max) + MARGIN;
    let height = tables.iter().map(|table| table.y + table.height()).fold(0., f32::max) + MARGIN;
    (width.max(400.), height.max(300.))
}

pub fn edge_points(tables: &[DiagramTable], edge: &DiagramEdge) -> Option<((f32, f32), (f32, f32))> {
    let from = tables.get(edge.from_table)?;
    let to = tables.get(edge.to_table)?;
    let from_y = from.column_y(&edge.from_column);
    let to_y = to.column_y(&edge.to_column);
    let (from_x, to_x) = if from.x + CARD_WIDTH <= to.x {
        (from.x + CARD_WIDTH, to.x)
    } else if to.x + CARD_WIDTH <= from.x {
        (from.x, to.x + CARD_WIDTH)
    } else {
        (from.x + CARD_WIDTH, to.x + CARD_WIDTH)
    };
    Some(((from_x, from_y), (to_x, to_y)))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn to_svg(tables: &[DiagramTable], edges: &[DiagramEdge]) -> String {
    let (width, height) = canvas_size(tables);
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{height:.0}\" viewBox=\"0 0 {width:.0} {height:.0}\" font-family=\"Menlo, monospace\" font-size=\"11\">\n<rect width=\"100%\" height=\"100%\" fill=\"#ffffff\"/>\n"
    );
    for edge in edges {
        if let Some(((x1, y1), (x2, y2))) = edge_points(tables, edge) {
            let bend = ((x2 - x1).abs() / 2.).max(40.);
            let (c1, c2) = if x1 <= x2 { (x1 + bend, x2 - bend) } else { (x1 - bend, x2 + bend) };
            svg.push_str(&format!(
                "<path d=\"M {x1:.1} {y1:.1} C {c1:.1} {y1:.1}, {c2:.1} {y2:.1}, {x2:.1} {y2:.1}\" stroke=\"#4f8cff\" stroke-width=\"1.5\" fill=\"none\"/>\n"
            ));
        }
    }
    for table in tables {
        let (x, y, h) = (table.x, table.y, table.height());
        svg.push_str(&format!(
            "<g><rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{CARD_WIDTH}\" height=\"{h:.1}\" rx=\"6\" fill=\"#f5f6f8\" stroke=\"#c9ced6\"/>\n<rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{CARD_WIDTH}\" height=\"{HEADER_HEIGHT}\" rx=\"6\" fill=\"#2f6fed\"/>\n<text x=\"{:.1}\" y=\"{:.1}\" fill=\"#ffffff\" font-weight=\"bold\">{}</text>\n",
            x + 10.,
            y + 19.,
            escape(&table.name)
        ));
        for (index, column) in table.columns.iter().take(MAX_VISIBLE_COLUMNS).enumerate() {
            let row_y = y + HEADER_HEIGHT + index as f32 * ROW_HEIGHT + 14.;
            let marker = if column.primary { "PK " } else if column.foreign { "FK " } else { "" };
            svg.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{row_y:.1}\" fill=\"#1c2028\">{}{}</text><text x=\"{:.1}\" y=\"{row_y:.1}\" fill=\"#5b6270\" text-anchor=\"end\">{}</text>\n",
                x + 10.,
                marker,
                escape(&column.name),
                x + CARD_WIDTH - 10.,
                escape(&column.data_type.chars().take(18).collect::<String>())
            ));
        }
        if table.columns.len() > MAX_VISIBLE_COLUMNS {
            let row_y = y + HEADER_HEIGHT + MAX_VISIBLE_COLUMNS as f32 * ROW_HEIGHT + 14.;
            svg.push_str(&format!(
                "<text x=\"{:.1}\" y=\"{row_y:.1}\" fill=\"#9aa0aa\">+{} more</text>\n",
                x + 10.,
                table.columns.len() - MAX_VISIBLE_COLUMNS
            ));
        }
        svg.push_str("</g>\n");
    }
    svg.push_str("</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(name: &str, columns: &[&str]) -> DiagramTable {
        DiagramTable {
            name: name.into(),
            columns: columns
                .iter()
                .map(|column| DiagramColumn {
                    name: column.to_string(),
                    data_type: "int".into(),
                    primary: *column == "id",
                    foreign: column.ends_with("_id"),
                })
                .collect(),
            x: 0.,
            y: 0.,
        }
    }

    fn sample() -> (Vec<DiagramTable>, Vec<DiagramEdge>) {
        let tables = vec![
            table("users", &["id", "email"]),
            table("orders", &["id", "user_id"]),
            table("items", &["id", "order_id"]),
            table("settings", &["id"]),
        ];
        let edges = vec![
            DiagramEdge { from_table: 1, from_column: "user_id".into(), to_table: 0, to_column: "id".into() },
            DiagramEdge { from_table: 2, from_column: "order_id".into(), to_table: 1, to_column: "id".into() },
        ];
        (tables, edges)
    }

    #[test]
    fn arranges_without_overlaps() {
        let (mut tables, edges) = sample();
        arrange(&mut tables, &edges);
        for (i, a) in tables.iter().enumerate() {
            for b in tables.iter().skip(i + 1) {
                let separate_x = a.x + CARD_WIDTH <= b.x || b.x + CARD_WIDTH <= a.x;
                let separate_y = a.y + a.height() <= b.y || b.y + b.height() <= a.y;
                assert!(separate_x || separate_y, "{} overlaps {}", a.name, b.name);
            }
        }
        assert_eq!(tables[1].x, MARGIN);
        assert_eq!(tables[1].y, MARGIN);
    }

    #[test]
    fn edges_connect_column_rows_and_svg_is_escaped() {
        let (mut tables, edges) = sample();
        tables[0].name = "a<b".into();
        arrange(&mut tables, &edges);
        let ((_, from_y), (_, to_y)) = edge_points(&tables, &edges[0]).unwrap();
        assert_eq!(from_y, tables[1].y + HEADER_HEIGHT + ROW_HEIGHT * 1.5);
        assert_eq!(to_y, tables[0].y + HEADER_HEIGHT + ROW_HEIGHT * 0.5);
        let svg = to_svg(&tables, &edges);
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("a&lt;b"));
        assert_eq!(svg.matches("<path").count(), 2);
    }
}
