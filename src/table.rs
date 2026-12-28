use super::*;
use monitor::{Snapshot, Task, bytes, duration};
use native::Key;
use std::collections::{HashMap, HashSet};
#[derive(Clone, PartialEq, Eq, Default)]
pub enum Target {
    #[default]
    None,
    Process(Key),
    Group(String),
    Session(u32, String),
    Service(String),
    Startup(String, String),
    History(String),
}
pub struct Cell {
    pub text: String,
    pub value: Option<f64>,
}
fn text(s: impl ToString) -> Cell {
    Cell {
        text: s.to_string(),
        value: None,
    }
}
fn number(n: f64, s: impl ToString) -> Cell {
    Cell {
        text: s.to_string(),
        value: Some(n),
    }
}
fn count(n: u32) -> Cell {
    number(n as f64, n)
}
fn size(n: u64) -> Cell {
    number(n as f64, bytes(n as f64))
}
fn percent(n: f32) -> Cell {
    number(n as f64, format!("{n:.1}%"))
}
fn rate(n: f64) -> Cell {
    number(n, format!("{}/s", bytes(n)))
}
pub struct Row {
    pub target: Target,
    pub cells: Vec<Cell>,
    pub path: String,
    pub hint: String,
    pub depth: usize,
    pub heading: bool,
    pub expandable: bool,
}
impl Row {
    fn new(target: Target, cells: Vec<Cell>) -> Self {
        Self {
            target,
            cells,
            path: String::new(),
            hint: String::new(),
            depth: 0,
            heading: false,
            expandable: false,
        }
    }
    fn meta(mut self, path: &str, hint: &str) -> Self {
        self.path = path.into();
        self.hint = hint.into();
        self
    }
    fn matches(&self, q: &str) -> bool {
        q.is_empty()
            || self.path.to_lowercase().contains(q)
            || self.hint.to_lowercase().contains(q)
            || self.cells.iter().any(|c| c.text.to_lowercase().contains(q))
    }
}
pub fn group_key(t: &Task) -> String {
    if t.path.is_empty() {
        t.name.clone()
    } else {
        t.path.clone()
    }
}
pub fn priority(t: &Task) -> &'static str {
    native::PRIORITIES
        .iter()
        .find(|(_, id)| *id == t.info.priority)
        .map_or("Unknown", |v| v.0)
}
fn name(t: &Task) -> &str {
    t.name.strip_suffix(".exe").unwrap_or(&t.name)
}
fn summary(tasks: &[&Task], label: &str, status: &str) -> Vec<Cell> {
    let gpu = tasks.iter().filter_map(|t| t.gpu).reduce(f32::max);
    vec![
        text(label),
        text(status),
        percent(tasks.iter().map(|t| t.cpu).sum::<f32>().min(100.)),
        size(tasks.iter().map(|t| t.ram).sum()),
        rate(tasks.iter().map(|t| t.io).sum()),
        gpu.map_or_else(|| text("N/A"), percent),
    ]
}
fn task_row(t: &Task) -> Row {
    let label = if t.window.title.is_empty() {
        format!("{}  ({})", name(t), t.key().pid)
    } else {
        t.window.title.clone()
    };
    let mut row = Row::new(Target::Process(t.key()), summary(&[t], &label, t.status()))
        .meta(&t.path, &format!("{}    PID {}", t.name, t.key().pid));
    row.depth = 1;
    row
}
pub fn columns(page: usize) -> &'static [(&'static str, f32)] {
    match page {
        0 => &[
            ("Name", 290.),
            ("Status", 132.),
            ("CPU", 102.),
            ("Memory", 118.),
            ("I/O", 120.),
            ("GPU", 92.),
        ],
        2 => &[
            ("Name", 260.),
            ("CPU time", 115.),
            ("Read", 110.),
            ("Written", 110.),
            ("Peak memory", 139.),
        ],
        3 => &[
            ("Name", 230.),
            ("Status", 105.),
            ("Source", 176.),
            ("Command", 320.),
        ],
        4 => &[
            ("User", 290.),
            ("Status", 132.),
            ("CPU", 102.),
            ("Memory", 118.),
            ("I/O", 120.),
            ("GPU", 92.),
        ],
        5 => &[
            ("Name", 220.),
            ("PID", 79.),
            ("Status", 120.),
            ("Session", 143.),
            ("CPU", 80.),
            ("Memory", 110.),
            ("Threads", 83.),
            ("Handles", 92.),
            ("Priority", 132.),
            ("Parent PID", 106.),
            ("CPU time", 118.),
            ("Up time", 111.),
            ("Image path", 475.),
        ],
        6 => &[
            ("Name", 234.),
            ("PID", 88.),
            ("Description", 365.),
            ("Status", 126.),
        ],
        _ => &[],
    }
}
#[derive(Default)]
pub struct Table {
    pub rows: Vec<Row>,
    pub expanded: HashSet<String>,
    pub collapsed: [bool; 3],
    pub sort: usize,
    pub descending: bool,
    pub selected: Target,
    pub scroll: bool,
    pub dirty: bool,
}
impl Table {
    pub fn reset(&mut self, page: usize) {
        self.selected = Target::None;
        self.sort = if page == 2 { 1 } else { 0 };
        self.descending = page == 2;
        self.expanded.clear();
        self.dirty = true;
    }
    pub fn toggle(&mut self, key: &str) {
        if !self.expanded.remove(key) {
            self.expanded.insert(key.into());
        }
        self.dirty = true;
    }
    fn order(&self, rows: &mut [Row]) {
        rows.sort_by_cached_key(|r| {
            let c = &r.cells[self.sort];
            (
                c.value.is_none() != self.descending,
                c.value.map_or(0, |x| x.to_bits()),
                if c.value.is_none() {
                    c.text.to_lowercase()
                } else {
                    String::new()
                },
                r.cells[0].text.to_lowercase(),
            )
        });
        if self.descending {
            rows.reverse()
        }
    }
    pub fn rebuild(&mut self, page: usize, s: &Snapshot, query: &str, group: bool) {
        self.dirty = false;
        let q = query.trim().to_lowercase();
        let mut rows = Vec::new();
        let mut children = HashMap::new();
        match page {
            0 => {
                let mut groups = HashMap::<String, Vec<&Task>>::new();
                for t in &s.tasks {
                    let key = if group {
                        group_key(t)
                    } else {
                        t.key().pid.to_string()
                    };
                    groups.entry(key).or_default().push(t);
                }
                let mut cats: [Vec<Row>; 3] = Default::default();
                for (key, mut list) in groups {
                    list.sort_by_key(|t| (t.category, t.key().pid));
                    let t = list[0];
                    let multiple = list.len() > 1;
                    let label = if multiple {
                        format!("{}  ({})", name(t), list.len())
                    } else {
                        name(t).to_owned()
                    };
                    let status = if list.iter().any(|p| p.window.hung) {
                        "Not responding"
                    } else {
                        t.status()
                    };
                    let mut row = Row::new(
                        if multiple {
                            Target::Group(key.clone())
                        } else {
                            Target::Process(t.key())
                        },
                        summary(&list, &label, status),
                    )
                    .meta(
                        &t.path,
                        &format!("{}   PID {}", t.window.title, t.key().pid),
                    );
                    let matched = row.matches(&q);
                    if !matched && !list.iter().any(|p| task_row(p).matches(&q)) {
                        continue;
                    }
                    row.expandable = multiple;
                    if multiple && (self.expanded.contains(&key) || !matched) {
                        let mut sub = list.iter().map(|p| task_row(p)).collect::<Vec<_>>();
                        self.order(&mut sub);
                        children.insert(key, sub);
                    }
                    cats[t.category].push(row)
                }
                for (i, items) in cats.iter_mut().enumerate() {
                    if items.is_empty() {
                        continue;
                    }
                    self.order(items);
                    let mut head = Row::new(
                        Target::None,
                        vec![text(format!(
                            "{}  ({})",
                            ["Apps", "Background processes", "Windows processes"][i],
                            items.len()
                        ))],
                    );
                    head.heading = true;
                    head.depth = i;
                    rows.push(head);
                    if self.collapsed[i] && q.is_empty() {
                        continue;
                    }
                    for item in items.drain(..) {
                        let sub = if let Target::Group(key) = &item.target {
                            children.remove(key)
                        } else {
                            None
                        };
                        rows.push(item);
                        if let Some(mut list) = sub {
                            rows.append(&mut list)
                        }
                    }
                }
                if !rows.iter().any(|r| r.target == self.selected) {
                    self.selected = Target::None;
                }
                self.rows = rows;
                return;
            }
            2 => {
                for h in &s.history {
                    rows.push(
                        Row::new(
                            Target::History(if h.path.is_empty() {
                                h.name.clone()
                            } else {
                                h.path.clone()
                            }),
                            vec![
                                text(&h.name),
                                number(h.cpu as f64, duration(h.cpu / 1000)),
                                size(h.read),
                                size(h.write),
                                size(h.peak),
                            ],
                        )
                        .meta(&h.path, ""),
                    )
                }
            }
            3 => {
                for item in &s.startup {
                    rows.push(
                        Row::new(
                            Target::Startup(item.name.clone(), item.location.clone()),
                            vec![
                                text(&item.name),
                                text(item.status),
                                text(&item.location),
                                text(&item.command),
                            ],
                        )
                        .meta("", &item.command),
                    )
                }
            }
            4 => {
                for user in &s.sessions {
                    let list = s
                        .tasks
                        .iter()
                        .filter(|t| t.session == user.id)
                        .collect::<Vec<_>>();
                    let mut row = Row::new(
                        Target::Session(user.id, user.name.clone()),
                        summary(
                            &list,
                            &format!("{}  ({})", user.name, list.len()),
                            user.state,
                        ),
                    );
                    row.expandable = true;
                    row.hint = format!("Session {}", user.id);
                    if self.expanded.contains(&user.id.to_string()) || !q.is_empty() {
                        let mut sub = list.iter().map(|p| task_row(p)).collect::<Vec<_>>();
                        if !row.matches(&q) {
                            sub.retain(|r| r.matches(&q))
                        }
                        self.order(&mut sub);
                        children.insert(user.id.to_string(), sub);
                    }
                    rows.push(row);
                }
            }
            5 => {
                for t in &s.tasks {
                    rows.push(
                        Row::new(
                            Target::Process(t.key()),
                            vec![
                                text(&t.name),
                                count(t.key().pid),
                                text(t.status()),
                                text(&t.owner),
                                percent(t.cpu),
                                size(t.ram),
                                count(t.threads),
                                count(t.info.handles),
                                text(priority(t)),
                                count(t.parent),
                                number(t.cpu_time as f64, duration(t.cpu_time / 1000)),
                                number(t.elapsed as f64, duration(t.elapsed)),
                                text(&t.path),
                            ],
                        )
                        .meta(&t.path, &t.window.title),
                    )
                }
            }
            6 => {
                for svc in &s.services {
                    rows.push(Row::new(
                        Target::Service(svc.name.clone()),
                        vec![
                            text(&svc.name),
                            if svc.pid == 0 {
                                text("")
                            } else {
                                count(svc.pid)
                            },
                            text(&svc.display),
                            text(svc.status),
                        ],
                    ))
                }
            }
            _ => {}
        }
        rows.retain(|r| {
            r.matches(&q)
                || matches!(&r.target, Target::Session(id, _)
                if children.get(&id.to_string()).is_some_and(|s| !s.is_empty()))
        });
        self.order(&mut rows);
        if page == 4 {
            let mut all = Vec::new();
            for row in rows {
                let sub = if let Target::Session(id, _) = &row.target {
                    children.remove(&id.to_string())
                } else {
                    None
                };
                all.push(row);
                if let Some(mut s) = sub {
                    all.append(&mut s)
                }
            }
            rows = all;
        }
        if !rows.iter().any(|r| r.target == self.selected) {
            self.selected = Target::None;
        }
        self.rows = rows;
    }
}
#[test]
fn grouping() {
    let mut s = Snapshot::default();
    for id in [42, 51] {
        let mut t = Task {
            name: "gauge.exe".into(),
            ram: 500,
            ..Default::default()
        };
        t.info.key.pid = id;
        s.tasks.push(t)
    }
    let mut table = Table::default();
    table.rebuild(0, &s, "", true);
    assert_eq!(table.rows[1].cells[3].value, Some(1000.));
    table.toggle("gauge.exe");
    table.rebuild(0, &s, "", true);
    assert_eq!(table.rows.len(), 4);
    table.rebuild(5, &s, "51", true);
    assert_eq!(table.rows.len(), 1);
    table.selected = table.rows[0].target.clone();
    table.rebuild(5, &s, "no such executable", true);
    assert!(table.selected == Target::None);
}
