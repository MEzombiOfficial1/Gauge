use super::*;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::mpsc,
    time::Instant,
};
use sysinfo::{Disks, Gpus, Networks, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
pub fn bytes(n: f64) -> String {
    let mut x = n;
    for suffix in ["B", "KB", "MB", "GB", "TB"] {
        if x < 1024. || suffix == "TB" {
            return if suffix == "B" {
                format!("{x:.0} B")
            } else {
                format!("{x:.1} {suffix}")
            };
        }
        x /= 1024.
    }
    String::new()
}
pub fn duration(n: u64) -> String {
    format!("{:02}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
}
#[derive(Clone, Default)]
pub struct Task {
    pub info: native::Info,
    pub parent: u32,
    pub name: String,
    pub path: String,
    pub owner: String,
    pub session: u32,
    pub window: native::Window,
    pub threads: u32,
    pub cpu: f32,
    pub gpu: Option<f32>,
    pub ram: u64,
    pub io: f64,
    pub elapsed: u64,
    pub cpu_time: u64,
    pub category: usize,
}
impl Task {
    pub fn key(&self) -> native::Key {
        self.info.key
    }
    pub fn protected(&self) -> bool {
        self.info.critical
            || self.key().pid <= 4
            || self.key().pid == std::process::id()
            || self.key().born == 0
    }
    pub fn status(&self) -> &'static str {
        if self.window.hung {
            "Not responding"
        } else if self.info.eco {
            "Efficiency"
        } else {
            "Running"
        }
    }
}
#[derive(Clone, Default)]
pub struct History {
    pub name: String,
    pub path: String,
    pub cpu: u64,
    pub read: u64,
    pub write: u64,
    pub peak: u64,
}
#[derive(Clone, Default)]
pub struct Metric {
    pub label: String,
    pub model: String,
    pub text: String,
    pub kind: usize,
    pub values: VecDeque<f32>,
    pub stats: Vec<(String, String)>,
    pub cores: Vec<VecDeque<f32>>,
    pub percent: bool,
}
#[derive(Clone)]
pub struct Startup {
    pub name: String,
    pub location: String,
    pub command: String,
    pub status: &'static str,
}
pub fn startups() -> Vec<Startup> {
    let mut out = Vec::new();
    for (root, scope) in [(CURRENT_USER, "Current user"), (LOCAL_MACHINE, "All users")] {
        for (sub, area) in [("", "Run"), ("WOW6432Node\\", "Run32")] {
            let key = format!(r"Software\{sub}Microsoft\Windows\CurrentVersion\Run");
            let Ok(run) = root.open(key) else { continue };
            let approved = root
                .open(format!(
                    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{area}"
                ))
                .ok();
            if let Ok(items) = run.values() {
                for (name, value) in items {
                    let command = String::from_utf16_lossy(value.as_wide())
                        .trim_end_matches('\0')
                        .to_string();
                    if command.is_empty() {
                        continue;
                    }
                    let state = approved
                        .as_ref()
                        .and_then(|k| k.get_bytes(&name).ok())
                        .and_then(|x| x.first().copied());
                    out.push(Startup {
                        name,
                        location: format!("{scope} · {area}"),
                        command,
                        status: startup_state(state),
                    });
                }
            }
        }
        let base = if scope == "Current user" {
            "APPDATA"
        } else {
            "ProgramData"
        };
        if let Some(path) = std::env::var_os(base) {
            let folder = std::path::PathBuf::from(path)
                .join(r"Microsoft\Windows\Start Menu\Programs\Startup");
            let approved=root.open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\StartupFolder").ok();
            if let Ok(files) = folder.read_dir() {
                for f in files.flatten() {
                    let name = f.file_name().to_string_lossy().to_string();
                    if name.eq_ignore_ascii_case("desktop.ini") || !f.path().is_file() {
                        continue;
                    }
                    let state = approved
                        .as_ref()
                        .and_then(|k| k.get_bytes(&name).ok())
                        .and_then(|x| x.first().copied());
                    out.push(Startup {
                        name,
                        location: format!("{scope} · Folder"),
                        command: f.path().display().to_string(),
                        status: startup_state(state),
                    });
                }
            }
        }
    }
    out
}
fn startup_state(flag: Option<u8>) -> &'static str {
    match flag {
        Some(3 | 7) => "Disabled",
        None | Some(2 | 6) => "Enabled",
        _ => "Unknown",
    }
}
#[derive(Default)]
pub struct Snapshot {
    pub tasks: Vec<Task>,
    pub charts: Vec<Metric>,
    pub sessions: Vec<native::Session>,
    pub services: Vec<native::Service>,
    pub startup: Vec<Startup>,
    pub history: Vec<History>,
    pub cpu: f32,
    pub memory: f32,
    pub disk: f64,
    pub gpu: Option<f32>,
    pub uptime: u64,
    pub error: String,
    pub icons: Vec<(String, TextureHandle)>,
    pub interval: f64,
}
pub enum Request {
    Page(usize),
    Speed(u64),
    Refresh,
    Reset,
}
pub struct Feed {
    pub rx: mpsc::Receiver<Snapshot>,
    pub tx: mpsc::Sender<Request>,
}
fn push(values: &mut VecDeque<f32>, value: f32) {
    if values.len() >= 60 {
        values.pop_front();
    }
    values.push_back(value);
}
#[derive(Default)]
struct Recorder {
    metrics: HashMap<String, Metric>,
    history: HashMap<String, History>,
    previous: HashMap<native::Key, (u64, u64, u64)>,
    icons: HashSet<String>,
    last: Option<Instant>,
}
impl Recorder {
    fn record(
        &mut self,
        model: String,
        label: &str,
        kind: usize,
        value: f32,
        text: String,
        stats: Vec<(&str, String)>,
    ) -> Metric {
        let m = self
            .metrics
            .entry(format!("{label}{model}"))
            .or_insert_with(|| Metric {
                label: label.into(),
                model,
                kind,
                percent: matches!(kind, 0 | 1 | 4),
                ..Default::default()
            });
        m.stats = stats.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
        m.text = text;
        push(&mut m.values, value);
        m.clone()
    }
    fn sample(
        &mut self,
        ctx: &Context,
        system: &mut System,
        devices: &mut Devices,
        page: usize,
    ) -> Snapshot {
        let mut snap = Snapshot::default();
        system.refresh_cpu_usage();
        system.refresh_memory();
        let refresh = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_disk_usage()
            .with_gpu_usage();
        system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
        let now = Instant::now();
        let first = self.last.is_none();
        let dt = self
            .last
            .replace(now)
            .map_or(1., |t| now.duration_since(t).as_secs_f64().max(0.01));
        snap.interval = dt;
        let n = system.cpus().len().max(1);
        snap.uptime = System::uptime().unwrap_or_default();
        snap.cpu = system.global_cpu_usage().clamp(0., 100.);
        snap.memory = system.used_memory() as f32 / system.total_memory().max(1) as f32 * 100.;
        let windows = native::windows();
        let threads = native::thread_counts();
        snap.sessions = native::sessions();
        let mut current = HashMap::new();
        let mut peaks = HashMap::<String, u64>::new();
        let mut handles = 0u64;
        let windir = std::env::var("WINDIR")
            .unwrap_or_else(|_| r"C:\Windows".into())
            .to_lowercase();
        for (pid, proc) in system.processes() {
            let pid = pid.as_u32();
            if pid == 0 {
                continue;
            }
            let info = native::info(pid);
            let path = proc
                .exe()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = proc.name().to_string_lossy().into_owned();
            let session = proc.session_id().map_or(0, |p| p.as_u32());
            let owner = snap
                .sessions
                .iter()
                .find(|s| s.id == session)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| {
                    if session == 0 {
                        "System".into()
                    } else {
                        format!("Session {session}")
                    }
                });
            let window = windows.get(&pid).cloned().unwrap_or_default();
            let category = if window.handle != 0 {
                0
            } else if path.to_lowercase().starts_with(&windir) || session == 0 {
                2
            } else {
                1
            };
            let usage = proc.disk_usage();
            let totals = (
                proc.accumulated_cpu_time(),
                usage.total_read_bytes,
                usage.total_written_bytes,
            );
            let prev = self.previous.get(&info.key).copied().unwrap_or(totals);
            current.insert(info.key, totals);
            let key = if path.is_empty() { &name } else { &path };
            let h = self.history.entry(key.clone()).or_insert_with(|| History {
                name: name.clone(),
                path: path.clone(),
                ..Default::default()
            });
            let (cpu, read, write) = (
                totals.0.saturating_sub(prev.0),
                totals.1.saturating_sub(prev.1),
                totals.2.saturating_sub(prev.2),
            );
            h.cpu += cpu;
            h.read += read;
            h.write += write;
            *peaks.entry(key.to_string()).or_default() += proc.memory();
            handles += info.handles as u64;
            snap.tasks.push(Task {
                info,
                parent: proc.parent().map_or(0, |x| x.as_u32()),
                name,
                path,
                owner,
                session,
                window,
                threads: threads.get(&pid).copied().unwrap_or(0),
                cpu: if first {
                    0.
                } else {
                    (proc.cpu_usage() / n as f32).clamp(0., 100.)
                },
                gpu: proc.gpu_usage(),
                ram: proc.memory(),
                io: (read + write) as f64 / dt,
                elapsed: proc.run_time(),
                cpu_time: totals.0,
                category,
            })
        }
        self.previous = current;
        for (key, ram) in peaks {
            if let Some(h) = self.history.get_mut(&key) {
                h.peak = h.peak.max(ram)
            }
        }
        if page == 2 {
            snap.history = self.history.values().cloned().collect()
        }
        if page == 3 {
            snap.startup = startups()
        }
        if page == 6 {
            match native::services() {
                Ok(list) => snap.services = list,
                Err(e) => snap.error = e.to_string(),
            }
        }
        let mut cpu = self.record(
            devices.brand.clone(),
            "CPU",
            0,
            snap.cpu,
            format!("{:.0}%", snap.cpu),
            vec![
                ("Utilization", format!("{:.1}%", snap.cpu)),
                ("Logical processors", n.to_string()),
                ("Physical cores", devices.physical.to_string()),
                ("Processes", snap.tasks.len().to_string()),
                ("Threads", threads.values().sum::<u32>().to_string()),
                ("Handles", handles.to_string()),
                ("Up time", duration(snap.uptime)),
            ],
        );
        devices.cores.resize(n, Default::default());
        for (v, c) in devices.cores.iter_mut().zip(system.cpus()) {
            push(v, c.usage())
        }
        if page == 1 {
            cpu.cores.clone_from(&devices.cores)
        }
        snap.charts.push(cpu);
        snap.charts.push(self.record(
            bytes(system.total_memory() as f64),
            "Memory",
            1,
            snap.memory,
            format!(
                "{:.0}%  ·  {}",
                snap.memory,
                bytes(system.used_memory() as f64)
            ),
            vec![
                ("In use", bytes(system.used_memory() as f64)),
                ("Available", bytes(system.available_memory() as f64)),
                ("Total", bytes(system.total_memory() as f64)),
                ("Swap used", bytes(system.used_swap() as f64)),
                ("Swap total", bytes(system.total_swap() as f64)),
            ],
        ));
        if let Some(disks) = &mut devices.disks {
            disks.refresh(true);
            for d in disks.iter() {
                let io = d.usage();
                let read = if first { 0. } else { io.read_bytes as f64 / dt };
                let write = if first {
                    0.
                } else {
                    io.written_bytes as f64 / dt
                };
                let rate = read + write;
                snap.disk += rate;
                snap.charts.push(self.record(
                    format!("{}  ·  {:?}", d.name().to_string_lossy(), d.kind()),
                    &format!("Disk {}", d.mount_point().display()),
                    2,
                    rate as f32,
                    format!("{}/s", bytes(rate)),
                    vec![
                        ("Read", format!("{}/s", bytes(read))),
                        ("Write", format!("{}/s", bytes(write))),
                        ("Capacity", bytes(d.total_space() as f64)),
                        ("Free space", bytes(d.available_space() as f64)),
                    ],
                ));
            }
        }
        if let Some(net) = &mut devices.net {
            net.refresh(true);
            let mut interfaces = net.iter().collect::<Vec<_>>();
            interfaces.sort_by_key(|(k, _)| *k);
            for (name, iface) in interfaces {
                if iface.total_received() + iface.total_transmitted() == 0
                    || name.to_string_lossy().contains("Loopback")
                {
                    continue;
                }
                let (rx, tx) = if first {
                    (0., 0.)
                } else {
                    (
                        iface.received() as f64 / dt,
                        iface.transmitted() as f64 / dt,
                    )
                };
                snap.charts.push(self.record(
                    name.to_string_lossy().into_owned(),
                    "Network",
                    3,
                    (rx + tx) as f32,
                    format!("{}/s", bytes(rx + tx)),
                    vec![
                        ("Receive", format!("{}/s", bytes(rx))),
                        ("Send", format!("{}/s", bytes(tx))),
                        ("Received", bytes(iface.total_received() as f64)),
                        ("Sent", bytes(iface.total_transmitted() as f64)),
                    ],
                ));
            }
        }
        if let Some(gpus) = &mut devices.gpus {
            gpus.refresh(true);
            for (i, g) in gpus.iter().enumerate() {
                let u = g.usage();
                if let Some(x) = u {
                    snap.gpu = Some(snap.gpu.unwrap_or(0.).max(x))
                }
                let text = u.map_or("Unavailable".into(), |x| format!("{x:.1}%"));
                snap.charts.push(self.record(
                    g.model().unwrap_or("Display adapter").into(),
                    &format!("GPU {i}"),
                    4,
                    u.unwrap_or(0.),
                    text.clone(),
                    vec![
                        ("Utilization", text),
                        (
                            "Capacity",
                            g.total_memory().map_or("Unavailable".into(), |m| bytes(m as f64)),
                        ),
                    ],
                ))
            }
        }
        if !first {
            let mut budget = 24;
            for category in 0..3 {
                for t in &snap.tasks {
                    if budget == 0 {
                        break;
                    }
                    if t.category != category
                        || t.path.is_empty()
                        || !self.icons.insert(t.path.clone())
                    {
                        continue;
                    }
                    budget -= 1;
                    if let Some(pixels) = native::icon(&t.path) {
                        snap.icons.push((
                            t.path.clone(),
                            ctx.load_texture(
                                "process",
                                ColorImage::from_rgba_premultiplied([32, 32], &pixels),
                                TextureOptions::LINEAR,
                            ),
                        ))
                    }
                }
            }
        }
        snap
    }
}
struct Devices {
    disks: Option<Disks>,
    net: Option<Networks>,
    gpus: Option<Gpus>,
    brand: String,
    physical: usize,
    cores: Vec<VecDeque<f32>>,
}
impl Feed {
    pub fn new(ctx: Context, speed: u64) -> Self {
        let (send, rx) = mpsc::sync_channel(1);
        let (tx, cmd) = mpsc::channel();
        std::thread::spawn(move || {
            let mut recorder = Recorder::default();
            let Ok(mut sys) = System::new() else {
                let _ = send.send(Snapshot {
                    error: "Could not start Windows counters".into(),
                    ..Default::default()
                });
                ctx.request_repaint();
                return;
            };
            sys.refresh_cpu_all();
            let mut devices = Devices {
                brand: sys
                    .cpus()
                    .first()
                    .map_or("Processor", |c| c.brand())
                    .trim()
                    .to_owned(),
                physical: System::physical_core_count().unwrap_or_default(),
                disks: Disks::new().ok(),
                net: Networks::new().ok(),
                gpus: Gpus::new().ok(),
                cores: vec![],
            };
            let mut page = 0;
            let mut speed = speed;
            loop {
                let start = Instant::now();
                let snap = recorder.sample(&ctx, &mut sys, &mut devices, page);
                if send.send(snap).is_err() {
                    break;
                }
                ctx.request_repaint();
                let delay = if speed == 0 {
                    Duration::from_secs(86400)
                } else {
                    Duration::from_millis(speed)
                        .saturating_sub(start.elapsed())
                        .max(Duration::from_millis(100))
                };
                match cmd.recv_timeout(delay) {
                    Ok(Request::Page(p)) => page = p,
                    Ok(Request::Speed(s)) => speed = s,
                    Ok(Request::Reset) => {
                        recorder.history.clear();
                        recorder.previous.clear();
                    }
                    Ok(Request::Refresh) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(_) => break,
                }
            }
        });
        Self { rx, tx }
    }
}
pub fn toggle_startup(item: &Startup) -> std::io::Result<()> {
    use std::io::Error;
    if !startups().iter().any(|s| {
        s.name == item.name
            && s.location == item.location
            && s.status == item.status
            && s.command == item.command
    }) {
        return Err(Error::other(
            "Startup entry changed. Refresh and try again.",
        ));
    }
    let root = if item.location.starts_with("Current user") {
        CURRENT_USER
    } else {
        LOCAL_MACHINE
    };
    let section = if item.location.ends_with("Folder") {
        "StartupFolder"
    } else if item.location.ends_with("Run32") {
        "Run32"
    } else {
        "Run"
    };
    let path =
        format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{section}");
    let key = root.create(path).map_err(Error::other)?;
    let mut data = match key.get_bytes(&item.name) {
        Ok(data) if data.len() == 12 && matches!(data[0], 2 | 3 | 6 | 7) => data,
        Err(e) if e.code().0 as u32 == 0x80070002 => vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        _ => {
            return Err(Error::other(
                "Manage this entry in Windows Startup settings.",
            ));
        }
    };
    data[0] ^= 1;
    let time = if data[0] & 1 == 1 {
        116444736000000000
            + std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64
                / 100
    } else {
        0
    };
    data[4..].copy_from_slice(&time.to_le_bytes());
    key.set_bytes(&item.name, windows_registry::Type::Bytes, &data)
        .map_err(Error::other)
}

#[test]
fn paused_feed_samples_each_requested_page() {
    let feed = Feed::new(Context::default(), 0);
    for page in 0..7 {
        if page != 0 {
            feed.tx.send(Request::Page(page)).unwrap();
        }
        let snap = feed.rx.recv_timeout(Duration::from_secs(15)).unwrap();
        assert!(snap.error.is_empty(), "{}", snap.error);
        assert!(snap.tasks.iter().any(|t| t.key().pid == std::process::id()));
        match page {
            1 => assert!(snap.charts.len() >= 2),
            2 => assert!(!snap.history.is_empty()),
            6 => assert!(!snap.services.is_empty()),
            _ => {}
        }
    }
}
