//! Local LFM3 chat worker: model import from Storage Access Framework handles, loading,
//! generation, cancellation, benchmarking and diagnostics. Only the worker touches the engine;
//! the UI thread exchanges [`LocalCommand`] / [`LocalEvent`] values and wakes through Rune's
//! waker.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use rune::{FileHandle, Waker};
use serde_json::json;

use crate::local_engine::{self, EngineDone, LocalEngine};
use crate::prefs::PerformanceSettings;

pub const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const CONFIG_LIMIT: u64 = 1024 * 1024;
const TOKENIZER_LIMIT: u64 = 64 * 1024 * 1024;
const COPY_BUFFER: usize = 1024 * 1024;

pub fn accepts_model_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        && (name == "config.json" || name == "tokenizer.json" || name.ends_with(".safetensors"))
}

/// Copies `input` to `output`, refusing to write past `limit` bytes and stopping when
/// `cancelled` is true. Returns the bytes copied.
pub fn copy_bounded(
    input: &mut dyn Read,
    output: &mut dyn Write,
    limit: u64,
    cancelled: &dyn Fn() -> bool,
    mut progress: impl FnMut(u64),
) -> Result<u64, String> {
    let mut buffer = vec![0u8; COPY_BUFFER];
    let mut total = 0u64;
    loop {
        if cancelled() {
            return Err("Import interrompu".into());
        }
        let count = input
            .read(&mut buffer)
            .map_err(|e| format!("Lecture du modèle impossible : {e}"))?;
        if count == 0 {
            return Ok(total);
        }
        let count = count as u64;
        if count > limit.saturating_sub(total) {
            return Err("Le fichier dépasse l’espace autorisé pour le modèle".into());
        }
        output
            .write_all(&buffer[..count as usize])
            .map_err(|e| format!("Écriture du modèle impossible : {e}"))?;
        total += count;
        progress(total);
    }
}

pub fn validate_model_folder(folder: &Path) -> Result<(), String> {
    if !folder.join("config.json").is_file() || !folder.join("tokenizer.json").is_file() {
        return Err("Sélectionnez le dossier EXL3 contenant config.json et tokenizer.json".into());
    }
    let has_weights = std::fs::read_dir(folder)
        .map_err(|e| format!("Dossier de modèle illisible : {e}"))?
        .filter_map(Result::ok)
        .any(|e| {
            e.file_name().to_string_lossy().ends_with(".safetensors")
                && e.metadata()
                    .map(|m| m.is_file() && m.len() > 8)
                    .unwrap_or(false)
        });
    if !has_weights {
        return Err("Aucun poids Safetensors trouvé dans le dossier".into());
    }
    Ok(())
}

pub fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    format!(
        "{:x}-{:x}-{:x}",
        t,
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

pub enum LocalCommand {
    Import {
        handles: Vec<FileHandle>,
        settings: PerformanceSettings,
    },
    Load {
        path: PathBuf,
        settings: PerformanceSettings,
    },
    Send {
        messages: Vec<(String, String)>,
        max_tokens: usize,
    },
    Benchmark,
}

#[derive(Clone, Debug)]
pub enum LocalEvent {
    Status(String),
    Text(String),
    Ready,
    Done(EngineDone, String),
    BenchmarkDone(EngineDone, String),
    Stopped,
    Error(String),
    ModelImported(String),
}

pub struct LocalHandle {
    pub tx: Sender<LocalCommand>,
    pub rx: Receiver<LocalEvent>,
    pub cancel: Arc<AtomicBool>,
}

fn diagnostics(device: &str, settings: &PerformanceSettings, done: &EngineDone) -> String {
    serde_json::to_string_pretty(&json!({
        "app": "Rune",
        "schema": 1,
        "device": device,
        "settings": settings,
        "engine": done.event,
    }))
    .unwrap_or_else(|_| "{}".into())
}

pub fn spawn(waker: Waker, data_dir: PathBuf, device: String) -> LocalHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<LocalCommand>();
    let (ev_tx, ev_rx) = mpsc::channel::<LocalEvent>();
    let cancel = Arc::new(AtomicBool::new(false));
    let worker_cancel = Arc::clone(&cancel);
    let wake = waker.clone();
    std::thread::Builder::new()
        .name("rune-local".into())
        .spawn(move || worker(cmd_rx, ev_tx, wake, worker_cancel, data_dir, device))
        .ok();
    LocalHandle {
        tx: cmd_tx,
        rx: ev_rx,
        cancel,
    }
}

fn emit(tx: &Sender<LocalEvent>, waker: &Waker, event: LocalEvent) {
    if tx.send(event).is_ok() {
        waker();
    }
}

fn worker(
    commands: Receiver<LocalCommand>,
    events: Sender<LocalEvent>,
    waker: Waker,
    cancel: Arc<AtomicBool>,
    data_dir: PathBuf,
    device: String,
) {
    let mut engine: Option<LocalEngine> = None;
    let mut loaded_settings: Option<PerformanceSettings> = None;
    while let Ok(command) = commands.recv() {
        match command {
            LocalCommand::Import { handles, settings } => {
                cancel.store(false, Ordering::Relaxed);
                engine = None;
                loaded_settings = None;
                emit(
                    &events,
                    &waker,
                    LocalEvent::Status("Importation du modèle…".into()),
                );
                match import_handles(
                    &data_dir, handles, &settings, &cancel, &device, &events, &waker,
                ) {
                    Ok((path, loaded)) => {
                        engine = Some(loaded);
                        loaded_settings = Some(settings);
                        emit(
                            &events,
                            &waker,
                            LocalEvent::ModelImported(path.display().to_string()),
                        );
                        emit(&events, &waker, LocalEvent::Ready);
                    }
                    Err(e) => emit(&events, &waker, LocalEvent::Error(e)),
                }
            }
            LocalCommand::Load { path, settings } => {
                cancel.store(false, Ordering::Relaxed);
                engine = None;
                loaded_settings = None;
                emit(
                    &events,
                    &waker,
                    LocalEvent::Status("Chargement LFM3…".into()),
                );
                let result = {
                    let mut on_status =
                        |text: String| emit(&events, &waker, LocalEvent::Status(text));
                    local_engine::load(&path, &settings, &cancel, &mut on_status)
                };
                match result {
                    Ok(e) => {
                        engine = Some(e);
                        loaded_settings = Some(settings);
                        emit(&events, &waker, LocalEvent::Ready);
                    }
                    Err(_) if cancel.load(Ordering::Relaxed) => {
                        emit(&events, &waker, LocalEvent::Stopped)
                    }
                    Err(e) => emit(&events, &waker, LocalEvent::Error(e)),
                }
            }
            LocalCommand::Send {
                messages,
                max_tokens,
            } => {
                cancel.store(false, Ordering::Relaxed);
                let Some(e) = engine.as_mut() else {
                    emit(
                        &events,
                        &waker,
                        LocalEvent::Error("Chargez d’abord un modèle LFM3".into()),
                    );
                    continue;
                };
                let settings = loaded_settings.clone().unwrap_or_default();
                let mut on_status = |text: String| emit(&events, &waker, LocalEvent::Status(text));
                let mut on_text = |text: String| emit(&events, &waker, LocalEvent::Text(text));
                match local_engine::generate(
                    e,
                    &messages,
                    max_tokens,
                    &cancel,
                    &mut on_status,
                    &mut on_text,
                ) {
                    Ok(done) => {
                        let diag = diagnostics(&device, &settings, &done);
                        emit(&events, &waker, LocalEvent::Done(done, diag));
                    }
                    Err(_) if cancel.load(Ordering::Relaxed) => {
                        emit(&events, &waker, LocalEvent::Stopped)
                    }
                    Err(e) => emit(&events, &waker, LocalEvent::Error(e)),
                }
            }
            LocalCommand::Benchmark => {
                cancel.store(false, Ordering::Relaxed);
                let Some(e) = engine.as_mut() else {
                    emit(
                        &events,
                        &waker,
                        LocalEvent::Error("Chargez d’abord un modèle LFM3".into()),
                    );
                    continue;
                };
                let settings = loaded_settings.clone().unwrap_or_default();
                let mut on_status = |text: String| emit(&events, &waker, LocalEvent::Status(text));
                let mut on_text = |_text: String| {};
                match local_engine::benchmark(e, &cancel, &mut on_status, &mut on_text) {
                    Ok(done) => {
                        let diag = diagnostics(&device, &settings, &done);
                        emit(&events, &waker, LocalEvent::BenchmarkDone(done, diag));
                    }
                    Err(_) if cancel.load(Ordering::Relaxed) => {
                        emit(&events, &waker, LocalEvent::Stopped)
                    }
                    Err(e) => emit(&events, &waker, LocalEvent::Error(e)),
                }
            }
        }
    }
}

fn import_handles(
    data_dir: &Path,
    handles: Vec<FileHandle>,
    settings: &PerformanceSettings,
    cancel: &AtomicBool,
    _device: &str,
    events: &Sender<LocalEvent>,
    waker: &Waker,
) -> Result<(PathBuf, LocalEngine), String> {
    if handles.len() < 3 || handles.len() > 64 {
        return Err(
            "Sélectionnez le dossier 4bpw ou 8bpw EXL3 avec son tokenizer et ses poids".into(),
        );
    }
    let mut names = std::collections::HashSet::new();
    for h in &handles {
        let name = h.name();
        if !accepts_model_name(name) {
            return Err(format!("Nom de fichier refusé : {name}"));
        }
        if !names.insert(name.to_string()) {
            return Err(format!("Fichier en double : {name}"));
        }
    }
    let root = data_dir.join("models");
    std::fs::create_dir_all(&root).map_err(|e| format!("Stockage du modèle indisponible : {e}"))?;
    let stage = root.join(format!("import-{}", new_id()));
    std::fs::create_dir_all(&stage)
        .map_err(|e| format!("Création du dossier de modèle impossible : {e}"))?;
    let result = (|| -> Result<(PathBuf, LocalEngine), String> {
        let mut total = 0u64;
        for handle in handles {
            let name = handle.name().to_string();
            let file_limit = match name.as_str() {
                "config.json" => CONFIG_LIMIT,
                "tokenizer.json" => TOKENIZER_LIMIT,
                _ => MAX_BYTES,
            };
            let remaining = MAX_BYTES.saturating_sub(total).min(file_limit);
            if remaining == 0 {
                return Err("Budget de stockage du modèle dépassé".into());
            }
            emit_cancel(cancel)?;
            let mut reader = handle
                .reader()
                .map_err(|e| format!("Lecture de {name} impossible : {e}"))?;
            let destination = stage.join(&name);
            let mut output = std::fs::File::create(&destination)
                .map_err(|e| format!("Écriture de {name} impossible : {e}"))?;
            let mut last_report = 0u64;
            let copied = copy_bounded(
                &mut *reader,
                &mut output,
                remaining,
                &|| cancel.load(Ordering::Relaxed),
                |bytes| {
                    if bytes >= last_report + 64 * 1024 * 1024 {
                        last_report = bytes;
                        emit(
                            events,
                            waker,
                            LocalEvent::Status(format!(
                                "Importation {name} · {} Mio",
                                bytes / (1024 * 1024)
                            )),
                        );
                    }
                },
            )?;
            output.flush().ok();
            total += copied;
            emit(
                events,
                waker,
                LocalEvent::Status(format!("Importé {name} · {} Mio", total / (1024 * 1024))),
            );
        }
        validate_model_folder(&stage)?;
        emit(events, waker, LocalEvent::Status("Chargement LFM3…".into()));
        let mut on_status = |text: String| emit(events, waker, LocalEvent::Status(text));
        let engine = local_engine::load(&stage, settings, cancel, &mut on_status)?;
        Ok((stage.clone(), engine))
    })();
    match result {
        Ok(ok) => Ok(ok),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&stage);
            Err(e)
        }
    }
}

fn emit_cancel(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        Err("Import annulé".into())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_model_files_and_safe_names() {
        for ok in [
            "config.json",
            "tokenizer.json",
            "model-00001-of-00002.safetensors",
        ] {
            assert!(accepts_model_name(ok));
        }
        for bad in [
            "../config.json",
            "/model.safetensors",
            "model.py",
            "tokenizer_config.json",
            "",
        ] {
            assert!(!accepts_model_name(bad), "{bad}");
        }
    }

    #[test]
    fn copy_bounded_respects_the_exact_boundary_and_overflow() {
        let bytes = [1u8, 2, 3, 4];
        let mut out = Vec::new();
        assert_eq!(
            copy_bounded(&mut &bytes[..], &mut out, 4, &|| false, |_| {}).unwrap(),
            4
        );
        assert_eq!(out, bytes);
        let mut out = Vec::new();
        assert!(copy_bounded(&mut &bytes[..], &mut out, 3, &|| false, |_| {}).is_err());
        let mut out = Vec::new();
        assert!(copy_bounded(&mut &bytes[..], &mut out, 4, &|| true, |_| {}).is_err());
    }

    #[test]
    fn validate_folder_requires_config_tokenizer_and_weights() {
        let dir = std::env::temp_dir().join(format!("rune-import-validate-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(validate_model_folder(&dir).is_err());
        std::fs::write(dir.join("config.json"), b"{}").unwrap();
        std::fs::write(dir.join("tokenizer.json"), b"{}").unwrap();
        assert!(validate_model_folder(&dir).is_err());
        std::fs::write(dir.join("model.safetensors"), b"123456789").unwrap();
        validate_model_folder(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn worker_imports_then_loads_and_sends() {
        let data = std::env::temp_dir().join(format!("rune-local-worker-{}", new_id()));
        let waker: Waker = Arc::new(|| {});
        let handle = spawn(waker, data.clone(), "Test Device".into());
        let file = |name: &str, bytes: &[u8]| FileHandle::from_bytes(name, bytes.to_vec());
        let handles = vec![
            file("config.json", b"{}"),
            file("tokenizer.json", b"{}"),
            file("model.safetensors", b"123456789"),
        ];
        handle
            .tx
            .send(LocalCommand::Import {
                handles,
                settings: PerformanceSettings::default(),
            })
            .unwrap();
        let mut imported_path = None;
        let mut ready = false;
        for _ in 0..50 {
            match handle
                .rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
            {
                LocalEvent::ModelImported(p) => imported_path = Some(p),
                LocalEvent::Ready => {
                    ready = true;
                    break;
                }
                LocalEvent::Error(e) => panic!("unexpected error: {e}"),
                _ => {}
            }
        }
        assert!(ready, "worker must report ready");
        let path = PathBuf::from(imported_path.unwrap());
        assert!(path.join("config.json").is_file());
        assert!(path.join("tokenizer.json").is_file());
        assert!(path.join("model.safetensors").is_file());
        assert!(validate_model_folder(&path).is_ok());
        handle
            .tx
            .send(LocalCommand::Send {
                messages: vec![("user".into(), "Bonjour".into())],
                max_tokens: 64,
            })
            .unwrap();
        let mut text = String::new();
        let mut done = false;
        for _ in 0..200 {
            match handle
                .rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
            {
                LocalEvent::Text(t) => text = t,
                LocalEvent::Done(d, diag) => {
                    assert!(d.tokens > 0);
                    assert!(diag.contains("Test Device"));
                    done = true;
                    break;
                }
                LocalEvent::Error(e) => panic!("unexpected error: {e}"),
                _ => {}
            }
        }
        assert!(done && text.contains("Bonjour"));
        let bad = vec![
            file("config.json", b"{}"),
            file("tokenizer.json", b"{}"),
            file("../evil", b"x"),
        ];
        handle
            .tx
            .send(LocalCommand::Import {
                handles: bad,
                settings: PerformanceSettings::default(),
            })
            .unwrap();
        let mut error = None;
        for _ in 0..50 {
            if let LocalEvent::Error(e) = handle
                .rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
            {
                error = Some(e);
                break;
            }
        }
        assert!(error.unwrap().contains("refusé"));
        let _ = std::fs::remove_dir_all(&data);
    }
}
