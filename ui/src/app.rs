//! Application state, worker wiring and event handling for Rune Mobile.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use rune::{FileDialogOptions, Pixels, TextEdit, Tx, Waker};

use crate::http;
use crate::landscape;
use crate::local::{self, LocalCommand, LocalEvent};
use crate::prefs::{self, AppPrefs, ThemePref};
use crate::remote::{self, RemoteCommand, RemoteEvent, RemoteInfo, SessionDetail};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Local,
    Remote,
    Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatMsg {
    pub role: String,
    pub text: String,
    pub speed: Option<String>,
}

impl ChatMsg {
    pub fn user(text: impl Into<String>) -> Self {
        Self {
            role: "user".into(),
            text: text.into(),
            speed: None,
        }
    }
    pub fn assistant(text: impl Into<String>, speed: Option<String>) -> Self {
        Self {
            role: "assistant".into(),
            text: text.into(),
            speed,
        }
    }
}

pub struct LocalUi {
    pub messages: Vec<ChatMsg>,
    pub busy: bool,
    pub ready: bool,
    pub status: String,
    pub device: String,
    pub diagnostics: Option<String>,
    pub error: Option<String>,
    pub draft: TextEdit,
    pub rollback: Option<Vec<ChatMsg>>,
}

pub struct RemoteUi {
    pub url: TextEdit,
    pub code: TextEdit,
    pub prompt: TextEdit,
    pub session_prompt: TextEdit,
    pub connected: bool,
    pub connecting: bool,
    pub reconnecting: bool,
    pub saved_url: Option<String>,
    pub saved_token: Option<String>,
    pub error: Option<String>,
    pub info: RemoteInfo,
    pub open_id: Option<String>,
    pub detail: Option<SessionDetail>,
    pub loading_detail: bool,
    pub mode_plan: bool,
    pub session_plan: bool,
    pub folder: Option<String>,
    pub project_id: Option<String>,
    pub pending_clear_prompt: bool,
    pub pending_clear_message: bool,
    pub folder_menu: bool,
    pub project_menu: bool,
}

impl Default for RemoteUi {
    fn default() -> Self {
        Self {
            url: TextEdit::new(""),
            code: TextEdit::new(""),
            prompt: TextEdit::new(""),
            session_prompt: TextEdit::new(""),
            connected: false,
            connecting: false,
            reconnecting: false,
            saved_url: None,
            saved_token: None,
            error: None,
            info: RemoteInfo::default(),
            open_id: None,
            detail: None,
            loading_detail: false,
            mode_plan: false,
            session_plan: false,
            folder: None,
            project_id: None,
            pending_clear_prompt: false,
            pending_clear_message: false,
            folder_menu: false,
            project_menu: false,
        }
    }
}

pub struct State {
    pub tab: Tab,
    pub prefs: AppPrefs,
    pub device: String,
    pub data_dir: PathBuf,
    pub landscape_dark: Pixels,
    pub landscape_light: Pixels,
    pub landscape_hour: (u32, u32),
    pub local: LocalUi,
    pub remote: RemoteUi,
    pub clock: f64,
    pub copied: Option<(String, f64)>,
    pub notice: Option<(String, f64)>,
    local_tx: Option<Sender<LocalCommand>>,
    local_rx: Option<Receiver<LocalEvent>>,
    local_cancel: Arc<AtomicBool>,
    remote_tx: Option<Sender<RemoteCommand>>,
    remote_rx: Option<Receiver<RemoteEvent>>,
    waker: Option<Waker>,
    workers_started: bool,
    pub setup_error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

impl State {
    pub fn new() -> Self {
        let (data_dir, device) = crate::platform::host_config();
        let path = prefs::settings_path(&data_dir);
        let (prefs, migrated) = AppPrefs::load(&device, &path);
        if migrated {
            let _ = prefs.save(&path);
        }
        let (hour, minute) = landscape::hour_minute();
        let landscape_dark = landscape::render(true, hour, minute);
        let landscape_light = landscape::render(false, hour, minute);
        let saved_path_ok = prefs
            .local_model
            .as_ref()
            .is_some_and(|p| Path::new(p).is_dir());
        let status = if saved_path_ok {
            "LFM3 1.7B · modèle enregistré prêt à charger".into()
        } else {
            "Importez LFM3-1.7B EXL3 pour commencer".into()
        };
        let mut remote = RemoteUi::default();
        if let Some(url) = &prefs.remote_url {
            remote.url = TextEdit::new(url.clone());
            remote.saved_url = Some(url.clone());
        }
        if let Some(token) = &prefs.remote_token {
            remote.saved_token = Some(token.clone());
        }
        Self {
            tab: if prefs.remote_url.is_some() && prefs.remote_token.is_some() {
                Tab::Remote
            } else {
                Tab::Local
            },
            prefs,
            device: device.clone(),
            data_dir,
            landscape_dark,
            landscape_light,
            landscape_hour: (hour, minute),
            local: LocalUi {
                messages: Vec::new(),
                busy: false,
                ready: false,
                status,
                device,
                diagnostics: None,
                error: None,
                draft: TextEdit::new(""),
                rollback: None,
            },
            remote,
            clock: 0.0,
            copied: None,
            notice: None,
            local_tx: None,
            local_rx: None,
            local_cancel: Arc::new(AtomicBool::new(false)),
            remote_tx: None,
            remote_rx: None,
            waker: None,
            workers_started: false,
            setup_error: None,
        }
    }

    pub fn for_test() -> Self {
        let mut s = Self::new();
        s.prefs = AppPrefs::default();
        s.local.status = "Importez LFM3-1.7B EXL3 pour commencer".into();
        s.tab = Tab::Local;
        s
    }

    pub fn save_prefs(&mut self) {
        let path = prefs::settings_path(&self.data_dir);
        if let Err(e) = self.prefs.save(&path) {
            self.local.error = Some(format!("Préférences non enregistrées : {e}"));
        }
    }

    pub fn setup(&mut self, waker: Waker) {
        self.waker = Some(waker.clone());
        let waker_local = waker.clone();
        let handle = local::spawn(waker_local, self.data_dir.clone(), self.device.clone());
        self.local_tx = Some(handle.tx);
        self.local_rx = Some(handle.rx);
        self.local_cancel = handle.cancel;
        let remote = remote::spawn(waker);
        self.remote_tx = Some(remote.tx);
        self.remote_rx = Some(remote.rx);
        self.workers_started = true;
        if let (Some(url), Some(token)) = (
            self.remote.saved_url.clone(),
            self.remote.saved_token.clone(),
        ) {
            self.remote.connecting = true;
            self.send_remote_cmd(RemoteCommand::Connect {
                url,
                code: None,
                token: Some(token),
            });
        }
    }

    fn send_local_cmd(&self, command: LocalCommand) -> bool {
        match &self.local_tx {
            Some(tx) => tx.send(command).is_ok(),
            None => false,
        }
    }

    fn send_remote_cmd(&self, command: RemoteCommand) -> bool {
        match &self.remote_tx {
            Some(tx) => tx.send(command).is_ok(),
            None => false,
        }
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.clock = now;
        let mut changed = false;
        // Time of day changes refresh the Woodcut landscape.
        let (hour, minute) = landscape::hour_minute();
        if (hour, minute) != self.landscape_hour && minute == 0 {
            self.landscape_dark = landscape::render(true, hour, minute);
            self.landscape_light = landscape::render(false, hour, minute);
            self.landscape_hour = (hour, minute);
            changed = true;
        }
        let local_events: Vec<LocalEvent> = self
            .local_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for event in local_events {
            self.apply_local(event);
            changed = true;
        }
        let remote_events: Vec<RemoteEvent> = self
            .remote_rx
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for event in remote_events {
            self.apply_remote(event);
            changed = true;
        }
        let mut wake: Option<Duration> = None;
        if let Some((_, until)) = &self.copied {
            if now >= *until {
                self.copied = None;
                changed = true;
            } else {
                wake = Some(Duration::from_secs_f64((until - now).clamp(0.05, 60.0)));
            }
        }
        if let Some((_, until)) = &self.notice {
            if now >= *until {
                self.notice = None;
                changed = true;
            } else {
                let left = Duration::from_secs_f64((until - now).clamp(0.05, 60.0));
                wake = Some(wake.map_or(left, |w| w.min(left)));
            }
        }
        if let Some(w) = wake {
            tx.wake_after(w);
        }
        changed
    }

    fn apply_local(&mut self, event: LocalEvent) {
        match event {
            LocalEvent::Status(text) => self.local.status = text,
            LocalEvent::Text(text) => {
                if let Some(last) = self
                    .local
                    .messages
                    .last_mut()
                    .filter(|m| m.role == "assistant")
                {
                    last.text = text;
                } else {
                    self.local.messages.push(ChatMsg::assistant(text, None));
                }
            }
            LocalEvent::Ready => {
                self.local.ready = true;
                self.local.busy = false;
                self.local.error = None;
                self.local.diagnostics = None;
                self.local.status = "LFM3-1.7B · EXL3 · Vulkan".into();
            }
            LocalEvent::Done(done, diag) => {
                self.local.busy = false;
                self.local.ready = true;
                self.local.rollback = None;
                self.local.diagnostics = Some(diag);
                let speed = done
                    .rate
                    .filter(|r| r.is_finite() && *r >= 0.0)
                    .map(|r| format!("{r:.1} tok/s"));
                if let Some(last) = self
                    .local
                    .messages
                    .last_mut()
                    .filter(|m| m.role == "assistant")
                {
                    last.speed = speed;
                }
                self.local.status = format!("{} tokens · {:.1} s", done.tokens, done.total_seconds);
            }
            LocalEvent::BenchmarkDone(done, diag) => {
                self.local.busy = false;
                self.local.diagnostics = Some(diag);
                self.local.status = done
                    .rate
                    .filter(|r| r.is_finite() && *r >= 0.0)
                    .map(|r| format!("Benchmark : {r:.1} tok/s"))
                    .unwrap_or_else(|| "Benchmark terminé".into());
            }
            LocalEvent::Stopped => {
                self.local.busy = false;
                let empty = self
                    .local
                    .messages
                    .last()
                    .is_some_and(|m| m.role == "assistant" && m.text.trim().is_empty());
                if empty && let Some(previous) = self.local.rollback.take() {
                    self.local.messages = previous;
                }
                self.local.rollback = None;
                self.local.status = "Arrêté".into();
            }
            LocalEvent::Error(message) => {
                let had_model = self.local.ready || self.local.rollback.is_some();
                self.local.busy = false;
                if let Some(previous) = self.local.rollback.take() {
                    self.local.messages = previous;
                }
                // A failed generation or benchmark keeps the loaded model; a failed load/import
                // leaves this device without a ready model.
                self.local.ready = had_model;
                self.local.error = Some(message);
                self.local.status = "Échec".into();
            }
            LocalEvent::ModelImported(path) => {
                let old = self.prefs.local_model.replace(path.clone());
                if let Some(old) = old.filter(|p| p != &path) {
                    let old_path = PathBuf::from(&old);
                    let models_root = self.data_dir.join("models");
                    if old_path.starts_with(&models_root) && old_path != models_root {
                        let _ = std::fs::remove_dir_all(&old_path);
                    }
                }
                self.save_prefs();
            }
        }
    }

    fn apply_remote(&mut self, event: RemoteEvent) {
        match event {
            RemoteEvent::Paired { url, token } => {
                self.remote.url = TextEdit::new(url.clone());
                self.remote.code = TextEdit::new("");
                self.remote.saved_url = Some(url.clone());
                self.remote.saved_token = Some(token.clone());
                self.prefs.remote_url = Some(url);
                self.prefs.remote_token = Some(token);
                self.save_prefs();
                self.remote.error = None;
            }
            RemoteEvent::Connection {
                connected,
                error,
                reconnecting,
            } => {
                self.remote.connected = connected;
                self.remote.reconnecting = reconnecting;
                self.remote.connecting = false;
                if connected {
                    self.remote.error = None;
                } else if error.is_some() {
                    self.remote.error = error;
                }
            }
            RemoteEvent::Sessions(info) => {
                self.remote.info = info;
                self.remote.connecting = false;
                if self.remote.open_id.is_none() {
                    self.remote.loading_detail = false;
                }
            }
            RemoteEvent::Session { id, detail } => {
                if self.remote.open_id.as_deref() == Some(id.as_str()) {
                    self.remote.detail = Some(detail);
                    self.remote.loading_detail = false;
                }
            }
            RemoteEvent::Created { id } => {
                self.remote.open_id = Some(id);
                self.remote.detail = None;
                self.remote.loading_detail = true;
                if self.remote.pending_clear_prompt {
                    self.remote.prompt = TextEdit::new("");
                    self.remote.pending_clear_prompt = false;
                }
                self.remote.error = None;
                self.notice("Tâche lancée");
            }
            RemoteEvent::ActionDone(note) => {
                if self.remote.pending_clear_message {
                    self.remote.session_prompt = TextEdit::new("");
                    self.remote.pending_clear_message = false;
                }
                self.remote.error = None;
                self.notice(note);
            }
            RemoteEvent::ActionError(error) => {
                self.remote.error = Some(error.clone());
                self.remote.connecting = false;
                self.remote.pending_clear_prompt = false;
                self.remote.pending_clear_message = false;
            }
            RemoteEvent::Disconnected => {
                self.remote.connected = false;
                self.remote.connecting = false;
                self.remote.reconnecting = false;
                self.remote.error = None;
                self.remote.info = RemoteInfo::default();
                self.remote.open_id = None;
                self.remote.detail = None;
                self.remote.loading_detail = false;
                self.remote.pending_clear_prompt = false;
                self.remote.pending_clear_message = false;
            }
        }
    }

    pub fn notice(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), self.clock + 2.2));
    }

    pub fn copied(&mut self, key: &str, tx: &mut Tx) {
        self.copied = Some((key.to_string(), self.clock + 1.4));
        tx.wake_after(Duration::from_millis(1400));
    }

    // MARK: Local actions

    pub fn import_local(&mut self, tx: &mut Tx) {
        if self.local.busy {
            return;
        }
        tx.pick_files(
            FileDialogOptions {
                title: "Choisir les fichiers du modèle EXL3".into(),
                ..Default::default()
            }
            .filter("Modèle EXL3", &["json", "safetensors"]),
            |s: &mut State, result, _tx: &mut Tx| match result {
                Ok(Some(handles)) => {
                    let settings = s.prefs.performance.clone();
                    if s.send_local_cmd(LocalCommand::Import { handles, settings }) {
                        s.local.busy = true;
                        s.local.ready = false;
                        s.local.error = None;
                        s.local.diagnostics = None;
                        s.local.status = "Importation du modèle…".into();
                    } else {
                        s.local.error =
                            Some("Le moteur local n’est pas disponible dans cet aperçu".into());
                    }
                }
                Ok(None) => {}
                Err(e) => s.local.error = Some(format!("Sélecteur de fichiers : {e}")),
            },
        );
    }

    pub fn load_saved_local(&mut self) {
        if self.local.busy {
            return;
        }
        let Some(path) = self.prefs.local_model.clone() else {
            self.local.error = Some("Importez d’abord un modèle LFM3".into());
            return;
        };
        if !Path::new(&path).is_dir() {
            self.local.error = Some("Le dossier du modèle enregistré est introuvable".into());
            return;
        }
        let settings = self.prefs.performance.clone();
        if self.send_local_cmd(LocalCommand::Load {
            path: PathBuf::from(path),
            settings,
        }) {
            self.local.busy = true;
            self.local.ready = false;
            self.local.error = None;
            self.local.status = "Chargement LFM3…".into();
        } else {
            self.local.error = Some("Le moteur local n’est pas disponible dans cet aperçu".into());
        }
    }

    pub fn new_local_chat(&mut self) {
        if self.local.busy {
            return;
        }
        self.local.messages.clear();
        self.local.rollback = None;
        self.local.diagnostics = None;
        self.local.status = if self.local.ready {
            "LFM3-1.7B · EXL3 · Vulkan".into()
        } else {
            "Importez LFM3-1.7B EXL3 pour commencer".into()
        };
    }

    pub fn send_local(&mut self) {
        let prompt = self.local.draft.text.trim().to_string();
        if self.local.busy || !self.local.ready || prompt.is_empty() {
            return;
        }
        let previous = self.local.messages.clone();
        let mut request = previous.clone();
        request.push(ChatMsg::user(prompt.clone()));
        let mut next = request.clone();
        next.push(ChatMsg::assistant("", None));
        self.local.messages = next;
        self.local.rollback = Some(previous);
        self.local.draft = TextEdit::new("");
        self.local.error = None;
        self.local.diagnostics = None;
        self.local.status = "Préparation…".into();
        let messages = request.into_iter().map(|m| (m.role, m.text)).collect();
        if self.send_local_cmd(LocalCommand::Send {
            messages,
            max_tokens: 256,
        }) {
            self.local.busy = true;
        } else {
            self.local.error = Some("Le moteur local n’est pas disponible dans cet aperçu".into());
            self.local.rollback = None;
        }
    }

    pub fn stop_local(&mut self) {
        if self.local.busy {
            self.local_cancel
                .store(true, std::sync::atomic::Ordering::Relaxed);
            self.local.status = "Arrêt…".into();
        }
    }

    pub fn benchmark_local(&mut self) {
        if self.local.busy || !self.local.ready {
            return;
        }
        self.local.busy = true;
        self.local.error = None;
        self.local.diagnostics = None;
        self.local.status = "Benchmark…".into();
        if !self.send_local_cmd(LocalCommand::Benchmark) {
            self.local.busy = false;
            self.local.error = Some("Le moteur local n’est pas disponible dans cet aperçu".into());
        }
    }

    pub fn copy_diagnostics(&mut self, tx: &mut Tx) {
        if let Some(d) = self.local.diagnostics.clone() {
            tx.copy(d);
            self.copied("diagnostics", tx);
            self.notice("Diagnostic copié");
        }
    }

    pub fn dismiss_local_error(&mut self) {
        self.local.error = None;
    }

    pub fn dismiss_remote_error(&mut self) {
        self.remote.error = None;
    }

    // MARK: Remote actions

    pub fn connect_remote(&mut self) {
        if self.remote.connecting {
            return;
        }
        let raw = self.remote.url.text.trim().to_string();
        let base = match http::parse_base_url(&raw) {
            Ok(b) => b,
            Err(e) => {
                self.remote.error = Some(e);
                return;
            }
        };
        let code = self.remote.code.text.trim().to_string();
        let saved_token = self.remote.saved_url.as_deref() == Some(base.text.as_str())
            || self.remote.saved_url.as_deref() == Some(raw.as_str());
        let token = if code.is_empty() && saved_token {
            self.remote.saved_token.clone()
        } else {
            None
        };
        if code.is_empty() && token.is_none() {
            self.remote.error =
                Some("Saisissez le code d’appairage affiché sur le PC (Server → Téléphone)".into());
            return;
        }
        self.remote.error = None;
        self.remote.connecting = true;
        if !self.send_remote_cmd(RemoteCommand::Connect {
            url: base.text,
            code: (!code.is_empty()).then_some(code),
            token,
        }) {
            self.remote.connecting = false;
            self.remote.error = Some("Connexion indisponible dans cet aperçu".into());
        }
    }

    pub fn reconnect_remote(&mut self) {
        self.remote.error = None;
        self.remote.reconnecting = true;
        if !self.send_remote_cmd(RemoteCommand::Reconnect) {
            self.remote.reconnecting = false;
        }
    }

    pub fn disconnect_remote(&mut self) {
        self.remote.saved_url = None;
        self.remote.saved_token = None;
        self.remote.code = TextEdit::new("");
        self.prefs.remote_url = None;
        self.prefs.remote_token = None;
        self.save_prefs();
        self.remote.connected = false;
        self.remote.connecting = false;
        self.remote.reconnecting = false;
        self.remote.info = RemoteInfo::default();
        self.remote.open_id = None;
        self.remote.detail = None;
        self.remote.loading_detail = false;
        self.send_remote_cmd(RemoteCommand::Disconnect);
    }

    pub fn refresh_remote(&mut self) {
        self.send_remote_cmd(RemoteCommand::Refresh);
    }

    pub fn open_remote(&mut self, id: String) {
        self.remote.open_id = Some(id.clone());
        self.remote.detail = None;
        self.remote.loading_detail = true;
        self.remote.error = None;
        self.remote.session_prompt = TextEdit::new("");
        self.remote.session_plan = false;
        self.send_remote_cmd(RemoteCommand::Open(id));
    }

    pub fn close_remote_session(&mut self) {
        self.remote.open_id = None;
        self.remote.detail = None;
        self.remote.loading_detail = false;
        self.remote.error = None;
        self.remote.session_prompt = TextEdit::new("");
        self.send_remote_cmd(RemoteCommand::CloseSession);
    }

    pub fn create_remote(&mut self) {
        let prompt = self.remote.prompt.text.trim().to_string();
        if prompt.is_empty() {
            self.remote.error = Some("Décrivez la tâche à lancer".into());
            return;
        }
        if !self.remote.connected {
            self.remote.error = Some("Connexion au PC requise".into());
            return;
        }
        let mode = if self.remote.mode_plan {
            "plan"
        } else {
            "agent"
        }
        .to_string();
        let folder = self.remote.folder.clone();
        let project_id = self.remote.project_id.clone();
        if self.send_remote_cmd(RemoteCommand::Create {
            prompt,
            mode,
            folder,
            project_id,
        }) {
            self.remote.pending_clear_prompt = true;
            self.remote.error = None;
        } else {
            self.remote.error = Some("Connexion indisponible dans cet aperçu".into());
        }
    }

    pub fn send_remote_message(&mut self) {
        let prompt = self.remote.session_prompt.text.trim().to_string();
        let Some(id) = self.remote.open_id.clone() else {
            return;
        };
        if prompt.is_empty() {
            return;
        }
        if !self.remote.connected {
            self.remote.error = Some("Connexion au PC requise".into());
            return;
        }
        let mode = if self.remote.session_plan {
            "plan"
        } else {
            "agent"
        }
        .to_string();
        if self.send_remote_cmd(RemoteCommand::Send {
            session_id: id,
            prompt,
            mode,
        }) {
            self.remote.pending_clear_message = true;
            self.remote.error = None;
        } else {
            self.remote.error = Some("Connexion indisponible dans cet aperçu".into());
        }
    }

    pub fn stop_remote(&mut self) {
        let id = self
            .remote
            .open_id
            .clone()
            .or_else(|| self.remote.detail.as_ref().map(|d| d.id.clone()));
        if let Some(id) = id {
            self.send_remote_cmd(RemoteCommand::Stop { session_id: id });
        }
    }

    // MARK: Preferences and engine options

    pub fn set_theme(&mut self, theme: ThemePref) {
        if self.prefs.theme != theme {
            self.prefs.theme = theme;
            self.save_prefs();
        }
    }

    pub fn change_perf(&mut self, update: impl FnOnce(&mut prefs::PerformanceSettings)) {
        update(&mut self.prefs.performance);
        self.save_prefs();
    }

    pub fn engine_option_changed(&mut self) {
        self.local.status = "Réglage enregistré · rechargez le modèle".into();
    }

    pub fn discard_remote_error(&mut self) {
        self.remote.error = None;
    }
}
