use super::*;
use monitor::Task;
use native::{Change, Key as ProcessKey};
use std::io;
#[derive(Clone, Copy)]
pub enum Command {
    End,
    Tree,
    Eco,
    Priority(u32),
    Affinity,
    Location,
    Properties,
    Copy,
    Focus,
    Details,
    Services,
    Service(&'static str),
    Session(bool),
    ToggleStartup,
    Reset,
}
pub enum Dialog {
    Run {
        path: String,
        args: String,
        admin: bool,
        first: bool,
    },
    Confirm(String, Job),
    Affinity {
        key: ProcessKey,
        mask: usize,
        available: usize,
    },
}
pub enum Job {
    Modify(Vec<ProcessKey>, Change),
    Service(String, &'static str),
    Session(u32, String, bool),
    Startup(monitor::Startup),
    Reset,
}
impl Dialog {
    pub fn run() -> Self {
        Self::Run {
            path: String::new(),
            args: String::new(),
            admin: false,
            first: true,
        }
    }
}
fn tree(tasks: &[Task], key: ProcessKey) -> Vec<ProcessKey> {
    let mut ids = vec![key];
    let mut i = 0;
    while i < ids.len() {
        let root = ids[i];
        for child in tasks
            .iter()
            .filter(|t| t.parent == root.pid && t.key().born >= root.born && !t.protected())
        {
            if !ids.contains(&child.key()) {
                ids.push(child.key())
            }
        }
        i += 1;
    }
    ids.reverse();
    ids
}
impl App {
    pub fn selected_tasks(&self) -> Vec<&Task> {
        self.snap
            .tasks
            .iter()
            .filter(|t| match &self.table.selected {
                Target::Group(key) => table::group_key(t) == *key,
                Target::Process(k) => t.key() == *k,
                _ => false,
            })
            .collect()
    }
    pub fn selected_service(&self) -> Option<&native::Service> {
        if let Target::Service(name) = &self.table.selected {
            return self.snap.services.iter().find(|s| s.name == *name);
        }
        None
    }
    pub fn finish(&mut self, ctx: &Context, result: io::Result<()>) {
        match result {
            Err(e) => self.notify(ctx, e),
            Ok(()) => {
                self.request(Request::Refresh);
                self.notify(ctx, "Done")
            }
        }
    }
    pub fn command(&mut self, ctx: &Context, cmd: Command) {
        let target = self.table.selected.clone();
        let list = self.selected_tasks();
        let task = list.first().copied();
        let path = self
            .table
            .rows
            .iter()
            .find(|r| r.target == target)
            .map_or("", |r| r.path.as_str());
        let pid = task
            .map(|t| t.key().pid)
            .or_else(|| self.selected_service().map(|s| s.pid));
        match cmd {
            Command::Copy => {
                if let Some(row) = self.table.rows.iter().find(|r| r.target == target) {
                    ctx.copy_text(
                        row.cells
                            .iter()
                            .map(|c| c.text.as_str())
                            .collect::<Vec<_>>()
                            .join("\t"),
                    )
                }
            }
            Command::Location => {
                if !path.is_empty() {
                    let result =
                        native::launch("explorer.exe", &format!("/select,\"{path}\""), false);
                    if let Err(e) = result {
                        self.notify(ctx, e)
                    }
                }
            }
            Command::Properties => {
                if !path.is_empty()
                    && let Err(e) = native::properties(path)
                {
                    self.notify(ctx, e)
                }
            }
            Command::Focus => {
                if let Some(t) = list.iter().find(|t| t.window.handle != 0) {
                    native::focus(&t.window, t.key().pid)
                }
            }
            Command::Details => {
                if let Some(pid) = pid
                    && let Some(t) = self.snap.tasks.iter().find(|t| t.key().pid == pid)
                {
                    let key = t.key();
                    self.navigate(5);
                    self.table.selected = Target::Process(key);
                    self.table.scroll = true
                }
            }
            Command::Services => {
                if let Some(pid) = pid {
                    self.navigate(6);
                    self.query = pid.to_string()
                }
            }
            Command::Service(action) => {
                if let Target::Service(name) = target {
                    self.dialog = Some(Dialog::Confirm(
                        format!(
                            "{action} the service {name}? Other applications may depend on it."
                        ),
                        Job::Service(name, action),
                    ))
                }
            }
            Command::Session(signout) => {
                if let Target::Session(id, name) = target {
                    let msg = if signout {
                        format!("Sign out {name}? Unsaved work in this session will be lost.")
                    } else {
                        format!("Disconnect {name}? Applications will keep running.")
                    };
                    self.dialog = Some(Dialog::Confirm(msg, Job::Session(id, name, signout)))
                }
            }
            Command::ToggleStartup => {
                if let Target::Startup(name, location) = target
                    && let Some(item) = self
                        .snap
                        .startup
                        .iter()
                        .find(|s| s.name == name && s.location == location)
                {
                    let action = if item.status == "Enabled" {
                        "Disable"
                    } else {
                        "Enable"
                    };
                    self.dialog = Some(Dialog::Confirm(
                        format!("{action} {name} at sign-in?"),
                        Job::Startup(item.clone()),
                    ))
                }
            }
            Command::Reset => {
                self.dialog = Some(Dialog::Confirm(
                    "Clear the history recorded since Gauge opened?".into(),
                    Job::Reset,
                ))
            }
            _ => {
                let Some(t) = task else { return };
                let keys: Vec<_> = list
                    .iter()
                    .filter(|t| !t.protected())
                    .map(|t| t.key())
                    .collect();
                if keys.is_empty() {
                    self.notify(ctx, "This process is protected or access is restricted.");
                    return;
                }
                let name = &t.name;
                let eco = !t.info.eco;
                self.dialog = Some(match cmd {
                    Command::End => Dialog::Confirm(
                        format!(
                            "End {} process(es) for {name}? Unsaved work can be lost.",
                            keys.len()
                        ),
                        Job::Modify(keys, Change::End),
                    ),
                    Command::Tree => {
                        let keys = tree(&self.snap.tasks, t.key());
                        Dialog::Confirm(
                            format!(
                                "End {name} and its child processes ({} total)? Unsaved work can be lost.",
                                keys.len()
                            ),
                            Job::Modify(keys, Change::End),
                        )
                    }
                    Command::Eco => Dialog::Confirm(
                        format!(
                            "{} efficiency mode for {name}? This changes power throttling and priority.",
                            if eco { "Enable" } else { "Disable" }
                        ),
                        Job::Modify(keys, Change::Efficiency(eco)),
                    ),
                    Command::Priority(p) => Dialog::Confirm(
                        format!(
                            "Change the priority of {name} to {}?",
                            native::PRIORITIES.iter().find(|x| x.1 == p).unwrap().0
                        ),
                        Job::Modify(keys, Change::Priority(p)),
                    ),
                    Command::Affinity => Dialog::Affinity {
                        key: t.key(),
                        mask: t.info.affinity,
                        available: t.info.available,
                    },
                    _ => return,
                })
            }
        }
    }
    fn execute(&mut self, ctx: &Context, job: Job) {
        match job {
            Job::Modify(keys, change) => {
                let mut failed = 0;
                let mut error = String::new();
                for key in keys {
                    if let Err(e) = native::modify(key, change) {
                        failed += 1;
                        error = e.to_string()
                    }
                }
                if failed == 0 {
                    self.table.selected = Target::None;
                    self.finish(ctx, Ok(()))
                } else {
                    self.notify(ctx, format!("{failed} failed. {error}"));
                    self.request(Request::Refresh)
                }
            }
            Job::Session(id, name, logout) => {
                self.finish(ctx, native::session_action(id, &name, logout))
            }
            Job::Startup(entry) => self.finish(ctx, monitor::toggle_startup(&entry)),
            Job::Reset => self.request(Request::Reset),
            Job::Service(name, action) => {
                let (tx, rx) = std::sync::mpsc::channel();
                self.pending_service = Some(rx);
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(native::service_action(&name, action));
                    ctx.request_repaint();
                });
            }
        }
    }
    pub fn modal(&mut self, ctx: &Context, c: Colors) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut close = false;
        let mut confirm = false;
        let mut job = None;
        let r = Modal::new(Id::new("action")).show(ctx, |ui| {
            ui.set_width(410.);
            ui.spacing_mut().item_spacing.y = 12.;
            motion::entrance(ui);
            match &mut dialog {
                Dialog::Run {
                    path,
                    args,
                    admin,
                    first,
                } => {
                    ui.heading("Run new task");
                    let input = ui.add(
                        TextEdit::singleline(path)
                            .desired_width(400.)
                            .hint_text("Program or file"),
                    );
                    if *first {
                        input.request_focus();
                        *first = false
                    }
                    ui.add(
                        TextEdit::singleline(args)
                            .desired_width(400.)
                            .hint_text("Arguments (optional)"),
                    );
                    ui.checkbox(admin, "Request administrator privileges");
                    ui.horizontal(|ui| {
                        if ui.button("Browse").animated(ui).clicked()
                            && let Some(p) = rfd::FileDialog::new().pick_file()
                        {
                            *path = p.display().to_string()
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !path.trim().is_empty()
                                && (ui.button("Run").animated(ui).clicked()
                                    || ctx.input(|i| i.key_pressed(egui::Key::Enter)))
                            {
                                match native::launch(path.trim().trim_matches('"'), args, *admin) {
                                    Ok(()) => {
                                        self.request(Request::Refresh);
                                        close = true
                                    }
                                    Err(e) => {
                                        self.notify(ctx, e);
                                        close = true
                                    }
                                }
                            }
                            if ui.button("Cancel").animated(ui).clicked() {
                                close = true
                            }
                        });
                    });
                }
                Dialog::Confirm(msg, _) => {
                    ui.heading("Confirm action");
                    ui.label(msg.as_str());
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").animated(ui).clicked() {
                            close = true
                        }
                        if ui
                            .button(RichText::new("Confirm").color(c.red))
                            .animated(ui)
                            .clicked()
                        {
                            close = true;
                            confirm = true
                        }
                    });
                }
                Dialog::Affinity {
                    key,
                    mask,
                    available,
                } => {
                    ui.heading("Processor affinity");
                    ui.label("Choose the logical processors available to this process.");
                    if ui.button("All processors").clicked() {
                        *mask = *available
                    }
                    ui.horizontal_wrapped(|ui| {
                        for i in 0..usize::BITS {
                            let bit = 1usize << i;
                            if *available & bit == 0 {
                                continue;
                            }
                            let mut on = *mask & bit != 0;
                            if ui.checkbox(&mut on, format!("CPU {i}")).changed() {
                                *mask ^= bit
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            close = true
                        }
                        if ui.add_enabled(*mask != 0, Button::new("Apply")).clicked() {
                            close = true;
                            job = Some(Job::Modify(vec![*key], Change::Affinity(*mask)))
                        }
                    });
                }
            }
        });
        if confirm {
            if let Dialog::Confirm(_, job) = dialog {
                self.execute(ctx, job)
            }
        } else if let Some(job) = job {
            self.execute(ctx, job)
        } else if !close && !r.should_close() {
            self.dialog = Some(dialog)
        }
    }
}
#[test]
fn respects_reused_parent_pid() {
    let proc = |pid, parent, born| Task {
        info: native::Info {
            key: ProcessKey { pid, born },
            ..Default::default()
        },
        parent,
        ..Default::default()
    };
    let list = [proc(81, 70, 200), proc(82, 81, 300), proc(83, 81, 100)];
    assert_eq!(
        tree(&list, list[0].key()),
        vec![list[1].key(), list[0].key()]
    );
}
