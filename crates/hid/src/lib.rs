//! HID-Manager: ein Thread besitzt alle Geräte. Hotplug, ruhend/getrennt, Schreib-Bündelung.

pub use hidapi;

use hidapi::{DeviceInfo as HidInfo, HidApi, HidDevice};
use log::{info, warn};
use mos_core::{ConnState, DevError, DevResult, Device, Discover, Event, State};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// Ein Treiber meldet sich mit einer Probe an: erkennt sein Gerät und öffnet es.
pub trait Probe: Send {
    fn name(&self) -> &'static str;
    /// Passt diese HID-Schnittstelle zu meinem Gerät?
    fn matches(&self, info: &HidInfo) -> bool;
    /// Aus allen passenden Schnittstellen eines Geräts die richtige öffnen.
    fn open(&self, api: &HidApi, ifaces: &[&HidInfo]) -> DevResult<Box<dyn Device>>;
}

pub enum Cmd {
    Apply { id: String, key: String, value: Value },
    Refresh(Option<String>),
    Enumerate(Sender<String>),
    Shutdown,
}

#[derive(Clone)]
pub struct Manager {
    tx: Sender<Cmd>,
}

impl Manager {
    /// Startet den HID-Thread. `virtuals` sind Demo-Geräte ohne Hardware.
    pub fn start<F>(probes: Vec<Box<dyn Probe>>, discovers: Vec<Box<dyn Discover>>, virtuals: Vec<Box<dyn Device>>, emit: F) -> Manager
    where
        F: Fn(Event) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("mos-hid".into())
            .spawn(move || Worker::new(probes, discovers, virtuals, Box::new(emit)).run(rx))
            .expect("HID-Thread konnte nicht starten");
        Manager { tx }
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    /// Liste aller HID-Schnittstellen für die Diagnose.
    pub fn enumerate(&self) -> String {
        let (tx, rx) = mpsc::channel();
        self.send(Cmd::Enumerate(tx));
        rx.recv_timeout(Duration::from_secs(3)).unwrap_or_else(|_| "HID-Thread antwortet nicht".into())
    }
}

/// Zeitpunkte des Takts.
const SCAN_EVERY: Duration = Duration::from_millis(1500);
/// Geräte ohne HID (Audio, Monitore, Xbox) seltener suchen: das Abfragen kostet mehr.
const DISCOVER_EVERY: Duration = Duration::from_secs(5);
const LIVE_EVERY: Duration = Duration::from_secs(5);
const FULL_EVERY: Duration = Duration::from_secs(120);
/// Schreibvorgänge warten so lange auf weitere Änderungen am selben Wert (Slider ziehen = 1 Schreibvorgang).
const COALESCE: Duration = Duration::from_millis(140);
/// Nach so vielen Zeitüberschreitungen in Folge gilt ein Gerät als ruhend.
const ASLEEP_AFTER: u32 = 2;
/// Gruppen-Präfix für Geräte, die nicht über HID gefunden werden.
const DISCOVERED: &str = "x:";
/// Nach so vielen USB-Fehlern in Folge wird das Gerät geschlossen und neu geöffnet.
const DROP_AFTER_IO_ERRORS: u32 = 3;
/// Ein Gerät, das sich nicht öffnen ließ, wird erst nach dieser Pause wieder versucht.
const RETRY_OPEN: Duration = Duration::from_secs(5);

struct Slot {
    dev: Box<dyn Device>,
    /// Schlüssel der HID-Gruppe (vid:pid), `None` bei Demo-Geräten.
    group: Option<String>,
    conn: ConnState,
    misses: u32,
    /// USB-Fehler in Folge. Erst nach mehreren gilt das Gerät als weg (Ausstecken erkennt der Scan sofort).
    io_errors: u32,
    /// Anzahl HID-Schnittstellen der Gruppe beim Öffnen. Ändert sie sich, wird ein passives Gerät neu geprüft.
    ifaces: usize,
    last_live: Instant,
    last_full: Instant,
    state: State,
}

struct Worker {
    probes: Vec<Box<dyn Probe>>,
    discovers: Vec<Box<dyn Discover>>,
    last_discover: Instant,
    emit: Box<dyn Fn(Event) + Send>,
    slots: BTreeMap<String, Slot>,
    pending: Vec<(String, String, Value, Instant)>,
    backoff: HashMap<String, Instant>,
    api: Option<HidApi>,
    last_scan: Instant,
    /// Wurde die HID-Liste schon einmal ins Log geschrieben?
    listed: bool,
}

impl Worker {
    fn new(probes: Vec<Box<dyn Probe>>, discovers: Vec<Box<dyn Discover>>, virtuals: Vec<Box<dyn Device>>, emit: Box<dyn Fn(Event) + Send>) -> Self {
        let mut w = Worker {
            probes,
            discovers,
            last_discover: Instant::now() - DISCOVER_EVERY,
            emit,
            slots: BTreeMap::new(),
            pending: Vec::new(),
            backoff: HashMap::new(),
            api: None,
            last_scan: Instant::now() - SCAN_EVERY,
            listed: false,
        };
        for dev in virtuals {
            w.add(dev, None, 0);
        }
        w
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        loop {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Cmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(Cmd::Apply { id, key, value }) => self.queue(id, key, value),
                Ok(Cmd::Refresh(id)) => self.refresh(id),
                Ok(Cmd::Enumerate(tx)) => {
                    let _ = tx.send(self.describe());
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.flush(false);
            if self.last_scan.elapsed() >= SCAN_EVERY {
                self.scan();
                self.last_scan = Instant::now();
            }
            if self.last_discover.elapsed() >= DISCOVER_EVERY {
                self.discover();
                self.last_discover = Instant::now();
            }
            self.poll();
        }
        self.flush(true);
    }

    fn queue(&mut self, id: String, key: String, value: Value) {
        // Tastenbelegung und Makros nicht zusammenfassen: jede Taste ist ein eigener Schreibvorgang.
        let mergeable = key != "keymap";
        if mergeable {
            if let Some(p) = self.pending.iter_mut().find(|p| p.0 == id && p.1 == key) {
                p.2 = value;
                p.3 = Instant::now();
                return;
            }
        }
        self.pending.push((id, key, value, Instant::now()));
    }

    fn flush(&mut self, all: bool) {
        let now = Instant::now();
        let (due, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending).into_iter().partition(|p| all || now.duration_since(p.3) >= COALESCE);
        self.pending = keep;
        for (id, key, value, _) in due {
            let Some(slot) = self.slots.get_mut(&id) else { continue };
            // Passive Geräte (Tastatur über Funk) nehmen nichts an. Profilwerte still verwerfen statt Fehler zu melden.
            if slot.dev.passive() {
                continue;
            }
            match slot.dev.apply(&key, &value) {
                Ok(patch) => {
                    slot.state.extend(patch.clone());
                    if !patch.is_empty() {
                        (self.emit)(Event::State { id: id.clone(), patch });
                    }
                }
                Err(e) => {
                    warn!("{id}: {key} schreiben fehlgeschlagen: {e}");
                    (self.emit)(Event::Error { id: Some(id.clone()), message: format!("{}: {e}", slot.dev.info().name) });
                    // Die Oberfläche hat den Wert schon angezeigt: den echten Stand zurückschicken.
                    if let Some(v) = slot.state.get(&key) {
                        (self.emit)(Event::State { id: id.clone(), patch: State::from([(key.clone(), v.clone())]) });
                    }
                    self.on_error(&id, e);
                }
            }
        }
    }

    fn api(&mut self) -> Option<&mut HidApi> {
        if self.api.is_none() {
            match HidApi::new() {
                Ok(a) => self.api = Some(a),
                Err(e) => {
                    warn!("HID nicht verfügbar: {e}");
                    return None;
                }
            }
        }
        self.api.as_mut()
    }

    /// Ein- und Ausstecken erkennen.
    fn scan(&mut self) {
        let Some(api) = self.api() else { return };
        if let Err(e) = api.refresh_devices() {
            warn!("HID-Liste: {e}");
            return;
        }
        let api = self.api.take().expect("api");
        let list: Vec<&HidInfo> = api.device_list().collect();

        // Weg = nicht mehr in der Liste. Nur das trennt ein Gerät.
        let present: Vec<String> = list.iter().map(|d| group_key(d)).collect();
        let gone: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, s)| s.group.as_ref().is_some_and(|g| !g.starts_with(DISCOVERED) && !present.contains(g)))
            .map(|(id, _)| id.clone())
            .collect();
        for id in gone {
            info!("{id} ausgesteckt");
            self.slots.remove(&id);
            (self.emit)(Event::Removed { id });
        }

        // Einmal alle Schnittstellen ins Log, damit man sieht, was Windows von jedem Gerät meldet.
        if !self.listed {
            self.listed = true;
            for d in &list {
                info!(
                    "HID {:04x}:{:04x} Seite {:04x} Usage {:04x} Interface {} \"{}\" {}",
                    d.vendor_id(),
                    d.product_id(),
                    d.usage_page(),
                    d.usage(),
                    d.interface_number(),
                    d.product_string().unwrap_or(""),
                    d.path().to_string_lossy().chars().take(60).collect::<String>()
                );
            }
        }

        // Passive Geräte neu prüfen, wenn sich ihre Schnittstellen geändert haben (z. B. Kabel dazu).
        let count = |g: &str| present.iter().filter(|p| p.as_str() == g).count();
        let stale: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, s)| s.dev.passive() && s.group.as_deref().is_some_and(|g| count(g) != s.ifaces))
            .map(|(id, _)| id.clone())
            .collect();
        for id in stale {
            info!("{id}: Schnittstellen geändert, wird neu geprüft");
            self.slots.remove(&id);
            (self.emit)(Event::Removed { id });
        }

        // Neu = passende Gruppe, die wir noch nicht offen haben.
        let mut opened = Vec::new();
        for probe in &self.probes {
            let mut groups: BTreeMap<String, Vec<&HidInfo>> = BTreeMap::new();
            for d in list.iter().filter(|d| probe.matches(d)) {
                groups.entry(group_key(d)).or_default().push(d);
            }
            for (group, ifaces) in groups {
                if self.slots.values().any(|s| s.group.as_deref() == Some(group.as_str())) {
                    continue;
                }
                if self.backoff.get(&group).is_some_and(|t| t.elapsed() < RETRY_OPEN) {
                    continue;
                }
                match probe.open(&api, &ifaces) {
                    Ok(dev) => {
                        info!("{} erkannt ({group})", dev.info().name);
                        self.backoff.remove(&group);
                        let n = count(&group);
                        opened.push((dev, group, n));
                    }
                    Err(e) => {
                        info!("{}: {group} noch nicht bereit: {e}", probe.name());
                        self.backoff.insert(group, Instant::now());
                    }
                }
            }
        }
        self.api = Some(api);
        for (dev, group, n) in opened {
            self.add(dev, Some(group), n);
        }
    }

    /// Geräte ohne HID: neue öffnen, verschwundene melden. Ihre Gruppe beginnt mit "x:".
    fn discover(&mut self) {
        let mut found: Vec<String> = Vec::new();
        let mut opened = Vec::new();
        for d in self.discovers.iter_mut() {
            for key in d.scan() {
                let group = format!("{DISCOVERED}{key}");
                found.push(group.clone());
                if self.slots.values().any(|s| s.group.as_deref() == Some(group.as_str())) {
                    continue;
                }
                if self.backoff.get(&group).is_some_and(|t| t.elapsed() < RETRY_OPEN) {
                    continue;
                }
                match d.open(&key) {
                    Ok(dev) => {
                        info!("{} erkannt ({key})", dev.info().name);
                        self.backoff.remove(&group);
                        opened.push((dev, group));
                    }
                    Err(e) => {
                        info!("{}: {key} noch nicht bereit: {e}", d.name());
                        self.backoff.insert(group, Instant::now());
                    }
                }
            }
        }
        let gone: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, s)| s.group.as_ref().is_some_and(|g| g.starts_with(DISCOVERED) && !found.contains(g)))
            .map(|(id, _)| id.clone())
            .collect();
        for id in gone {
            info!("{id} nicht mehr da");
            self.slots.remove(&id);
            (self.emit)(Event::Removed { id });
        }
        for (dev, group) in opened {
            self.add(dev, Some(group), 0);
        }
    }

    fn add(&mut self, mut dev: Box<dyn Device>, group: Option<String>, ifaces: usize) {
        let id = dev.info().id.clone();
        let (state, conn) = match dev.read_state() {
            Ok(s) => (s, ConnState::Connected),
            Err(DevError::Timeout) => (dev.read_live().unwrap_or_default(), ConnState::Asleep),
            Err(e) => {
                warn!("{id}: erstes Lesen fehlgeschlagen: {e}");
                (State::new(), ConnState::Asleep)
            }
        };
        (self.emit)(Event::Added { info: dev.info().clone(), caps: dev.capabilities(), state: state.clone(), conn });
        let now = Instant::now();
        self.slots.insert(id, Slot { dev, group, conn, misses: 0, io_errors: 0, ifaces, last_live: now, last_full: now, state });
    }

    fn poll(&mut self) {
        let ids: Vec<String> = self.slots.keys().cloned().collect();
        for id in ids {
            let Some(slot) = self.slots.get_mut(&id) else { continue };
            let full = slot.conn == ConnState::Asleep || slot.last_full.elapsed() >= FULL_EVERY;
            if slot.last_live.elapsed() < LIVE_EVERY {
                continue;
            }
            slot.last_live = Instant::now();
            let res = if full { slot.dev.read_state() } else { slot.dev.read_live() };
            match res {
                Ok(fresh) => {
                    if full {
                        slot.last_full = Instant::now();
                    }
                    slot.misses = 0;
                    slot.io_errors = 0;
                    let patch: State = fresh.into_iter().filter(|(k, v)| slot.state.get(k) != Some(v)).collect();
                    slot.state.extend(patch.clone());
                    if slot.conn != ConnState::Connected {
                        slot.conn = ConnState::Connected;
                        (self.emit)(Event::Conn { id: id.clone(), conn: ConnState::Connected });
                    }
                    if !patch.is_empty() {
                        (self.emit)(Event::State { id: id.clone(), patch });
                    }
                }
                Err(e) => self.on_error(&id, e),
            }
        }
    }

    fn on_error(&mut self, id: &str, e: DevError) {
        let Some(slot) = self.slots.get_mut(id) else { return };
        match e {
            DevError::Timeout => {
                slot.misses += 1;
                if slot.misses >= ASLEEP_AFTER && slot.conn == ConnState::Connected {
                    slot.conn = ConnState::Asleep;
                    (self.emit)(Event::Conn { id: id.into(), conn: ConnState::Asleep });
                }
            }
            DevError::Disconnected(msg) => {
                // Ein einzelner Fehler (z. B. Empfänger lehnt eine Anfrage ab, Maus schläft) trennt nicht.
                // Ausstecken erkennt der Scan über die Geräteliste. Erst nach mehreren Fehlern in Folge neu öffnen.
                slot.io_errors += 1;
                if slot.io_errors < DROP_AFTER_IO_ERRORS {
                    warn!("{id}: USB-Fehler {}/{DROP_AFTER_IO_ERRORS} ({msg})", slot.io_errors);
                    if slot.conn == ConnState::Connected {
                        slot.conn = ConnState::Asleep;
                        (self.emit)(Event::Conn { id: id.into(), conn: ConnState::Asleep });
                    }
                    return;
                }
                warn!("{id}: getrennt ({msg})");
                let group = slot.group.clone();
                self.slots.remove(id);
                if let Some(g) = group {
                    self.backoff.insert(g, Instant::now());
                }
                (self.emit)(Event::Removed { id: id.into() });
            }
            _ => {}
        }
    }

    fn refresh(&mut self, id: Option<String>) {
        if id.as_deref() == Some("*") || id.is_none() {
            self.backoff.clear();
            self.last_scan = Instant::now() - SCAN_EVERY;
        }
        for (sid, slot) in self.slots.iter_mut() {
            if id.as_deref().is_none_or(|x| x == "*" || x == sid) {
                slot.last_live = Instant::now() - LIVE_EVERY;
                slot.last_full = Instant::now() - FULL_EVERY;
            }
        }
    }

    fn describe(&mut self) -> String {
        let mut out = String::new();
        if let Some(api) = self.api() {
            let _ = api.refresh_devices();
            for d in api.device_list() {
                out.push_str(&format!(
                    "  {:04x}:{:04x}  page {:04x} usage {:02x}  if {:>2}  {}\n",
                    d.vendor_id(),
                    d.product_id(),
                    d.usage_page(),
                    d.usage(),
                    d.interface_number(),
                    d.product_string().unwrap_or("")
                ));
            }
        }
        out.push_str("\nOffene Geräte:\n");
        for (id, s) in &self.slots {
            out.push_str(&format!("  {id}  {:?}  Fehlversuche {}  USB-Fehler {}\n", s.conn, s.misses, s.io_errors));
        }
        out
    }
}

fn group_key(d: &HidInfo) -> String {
    format!("{:04x}:{:04x}", d.vendor_id(), d.product_id())
}

/// Lesen mit Zeitlimit. 0 Bytes = Zeitüberschreitung, Fehler = Gerät weg.
pub fn read(dev: &HidDevice, buf: &mut [u8], ms: i32) -> DevResult<usize> {
    match dev.read_timeout(buf, ms) {
        Ok(0) => Err(DevError::Timeout),
        Ok(n) => Ok(n),
        Err(e) => Err(DevError::Disconnected(e.to_string())),
    }
}

pub fn write(dev: &HidDevice, buf: &[u8]) -> DevResult<()> {
    dev.write(buf).map(|_| ()).map_err(|e| DevError::Disconnected(e.to_string()))
}

/// Eingangspuffer leeren, damit alte Antworten nicht als neue gelesen werden.
pub fn drain(dev: &HidDevice) {
    let mut b = [0u8; 65];
    while matches!(dev.read_timeout(&mut b, 0), Ok(n) if n > 0) {}
}
