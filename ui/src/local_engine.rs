//! Bridge to the LFM3 Vulkan engine. On Android it links `librune_android` (`engine/`) directly
//! into the Rune cdylib; on desktop hosts a deterministic stand-in keeps the UI testable without
//! a Vulkan device or model weights.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use serde_json::Value;

use crate::prefs::PerformanceSettings;

#[derive(Clone, Debug)]
pub struct EngineDone {
    pub tokens: usize,
    pub rate: Option<f64>,
    pub total_seconds: f64,
    pub event: Value,
}

#[cfg(target_os = "android")]
mod imp {
    use super::*;

    pub struct LocalEngine(engine::Engine);

    fn apply(s: &PerformanceSettings) -> Result<(), String> {
        use engine::vulkan as v;
        if !v::set_split_k(s.split_k as u32) {
            return Err("Split-K invalide".into());
        }
        v::set_fast_head(s.fast_head);
        v::set_gpu_conv_layer(s.gpu_conv_layer);
        v::set_experimental_kernels(s.cooperative_k5, s.specialized_mcg);
        v::set_gpu_greedy(s.gpu_greedy);
        v::set_gpu_attention_layer(s.gpu_attention_layer);
        if !v::set_ffn_splits(s.ffn_k4_split as u32, s.ffn_k5_split as u32) {
            return Err("Réglage FFN invalide".into());
        }
        if !v::set_layer_batch(s.layer_batch as u32) {
            return Err("Regroupement de couches invalide".into());
        }
        v::set_unroll2(s.unroll2);
        v::set_subgroup_head(s.subgroup_head);
        v::set_fused_norm(s.fused_norm);
        v::set_subgroup_norm(s.subgroup_norm);
        v::set_exl3_multiwave(s.exl3_multiwave);
        v::set_cooperative_k6(s.cooperative_k6);
        v::set_exl3_packed4(s.exl3_packed4);
        v::set_wave_head(s.wave_head);
        v::set_vector_head(s.vector_head);
        v::set_shuffle_hadamard(s.shuffle_hadamard);
        if !v::set_head_rows(s.head_rows as u32) {
            return Err("Lignes de tête invalides".into());
        }
        v::set_gpu_timestamps(s.gpu_timestamps);
        v::set_parallel_norm(s.parallel_norm);
        Ok(())
    }

    pub fn load(
        path: &Path,
        settings: &PerformanceSettings,
        cancel: &AtomicBool,
        on_status: &mut dyn FnMut(String),
    ) -> Result<LocalEngine, String> {
        apply(settings)?;
        let mut progress = |text: &str| on_status(text.to_string());
        let engine =
            engine::Engine::load(path, cancel, &mut progress).map_err(|e| e.to_string())?;
        Ok(LocalEngine(engine))
    }

    pub fn generate(
        engine: &mut LocalEngine,
        messages: &[(String, String)],
        max_tokens: usize,
        cancel: &AtomicBool,
        on_status: &mut dyn FnMut(String),
        on_text: &mut dyn FnMut(String),
    ) -> Result<EngineDone, String> {
        let input: Vec<engine::Message> = messages
            .iter()
            .map(|(role, content)| engine::Message {
                role: role.clone(),
                content: content.clone(),
            })
            .collect();
        let mut done = None;
        let result = engine.0.generate(&input, max_tokens, cancel, &mut |event| {
            match event.get("type").and_then(Value::as_str) {
                Some("status") => {
                    if let Some(text) = event.get("text").and_then(Value::as_str) {
                        on_status(text.to_string());
                    }
                }
                Some("text") => {
                    if let Some(text) = event.get("text").and_then(Value::as_str) {
                        on_text(text.to_string());
                    }
                }
                Some("done") => done = Some(event),
                _ => {}
            }
            Ok(())
        });
        match result {
            Ok(()) => {
                let event = done.unwrap_or_else(|| serde_json::json!({"type": "done"}));
                Ok(done_from_event(&event, "tokens", true))
            }
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn benchmark(
        engine: &mut LocalEngine,
        cancel: &AtomicBool,
        on_status: &mut dyn FnMut(String),
        on_text: &mut dyn FnMut(String),
    ) -> Result<EngineDone, String> {
        let mut done = None;
        let result = engine.0.benchmark(32, 128, cancel, &mut |event| {
            match event.get("type").and_then(Value::as_str) {
                Some("status") => {
                    if let Some(text) = event.get("text").and_then(Value::as_str) {
                        on_status(text.to_string());
                    }
                }
                Some("benchmark_done") => done = Some(event),
                _ => {}
            }
            Ok(())
        });
        let _ = on_text;
        match result {
            Ok(()) => {
                let event = done.unwrap_or_else(|| serde_json::json!({"type": "benchmark_done"}));
                Ok(done_from_event(&event, "decode_tokens", false))
            }
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(not(target_os = "android"))]
mod imp {
    use super::*;

    /// Desktop stand-in: validates the imported layout and replays a deterministic answer.
    pub struct LocalEngine {
        name: String,
    }

    pub fn load(
        path: &Path,
        _settings: &PerformanceSettings,
        cancel: &AtomicBool,
        on_status: &mut dyn FnMut(String),
    ) -> Result<LocalEngine, String> {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Chargement annulé".into());
        }
        if !path.join("config.json").is_file() || !path.join("tokenizer.json").is_file() {
            return Err(
                "Sélectionnez un dossier EXL3 contenant config.json et tokenizer.json".into(),
            );
        }
        on_status("Chargement du moteur simulé (bureau)…".into());
        Ok(LocalEngine {
            name: path.display().to_string(),
        })
    }

    pub fn generate(
        engine: &mut LocalEngine,
        messages: &[(String, String)],
        max_tokens: usize,
        cancel: &AtomicBool,
        on_status: &mut dyn FnMut(String),
        on_text: &mut dyn FnMut(String),
    ) -> Result<EngineDone, String> {
        on_status("Génération sur l’appareil (simulation bureau)…".into());
        let last = messages.last().map(|(_, c)| c.as_str()).unwrap_or("");
        let reply = format!(
            "Aperçu bureau : le moteur LFM3 réel tourne sur Android ({}). Reçu : « {last} ».",
            engine.name.rsplit('/').next().unwrap_or("modèle")
        );
        let mut text = String::new();
        for word in reply.split_inclusive(' ') {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Generation cancelled".into());
            }
            text.push_str(word);
            on_text(text.clone());
        }
        let event = serde_json::json!({
            "type": "done", "tokens": reply.split_whitespace().count().min(max_tokens),
            "prefill_seconds": 0.0, "decode_seconds": 0.0,
            "decode_tokens_per_second": Value::Null,
            "simulated": true
        });
        Ok(done_from_event(&event, "tokens", true))
    }

    pub fn benchmark(
        _engine: &mut LocalEngine,
        cancel: &AtomicBool,
        on_status: &mut dyn FnMut(String),
        _on_text: &mut dyn FnMut(String),
    ) -> Result<EngineDone, String> {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err("Benchmark cancelled".into());
        }
        on_status("Benchmark simulé (bureau)…".into());
        let event =
            serde_json::json!({"type": "benchmark_done", "decode_tokens": 128, "simulated": true});
        Ok(done_from_event(&event, "decode_tokens", false))
    }
}

pub use imp::LocalEngine;
pub use imp::benchmark;
pub use imp::generate;
pub use imp::load;

fn done_from_event(event: &Value, tokens_key: &str, _generation: bool) -> EngineDone {
    let tokens = event.get(tokens_key).and_then(Value::as_u64).unwrap_or(0) as usize;
    let rate = event
        .get("decode_tokens_per_second")
        .and_then(Value::as_f64);
    let prefill = event
        .get("prefill_seconds")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let decode = event
        .get("decode_seconds")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    EngineDone {
        tokens,
        rate,
        total_seconds: prefill + decode,
        event: event.clone(),
    }
}
