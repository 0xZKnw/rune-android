//! Preferences persisted as JSON in the app's private data directory: appearance, local LFM3
//! engine options (including the measured S24 profile and its one-time migration) and the
//! paired PC connection. Replaces the old Android `SharedPreferences` store.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

const FILE_NAME: &str = "settings.json";
const S24_MIGRATION: &str = "s24_parallel_norm_profile_v1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemePref {
    pub const ALL: [ThemePref; 3] = [ThemePref::System, ThemePref::Dark, ThemePref::Light];
    pub fn title(self) -> &'static str {
        match self {
            ThemePref::System => "Système",
            ThemePref::Dark => "Sombre",
            ThemePref::Light => "Clair",
        }
    }
}

/// Requested engine options. Native capability checks still decide the effective kernels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerformanceSettings {
    pub profile: String,
    pub split_k: i32,
    pub fast_head: bool,
    pub gpu_conv_layer: bool,
    pub cooperative_k5: bool,
    pub specialized_mcg: bool,
    pub gpu_greedy: bool,
    pub gpu_attention_layer: bool,
    pub ffn_k4_split: i32,
    pub ffn_k5_split: i32,
    pub layer_batch: i32,
    pub unroll2: bool,
    pub fused_norm: bool,
    pub subgroup_norm: bool,
    pub exl3_multiwave: bool,
    pub cooperative_k6: bool,
    pub exl3_packed4: bool,
    pub shuffle_hadamard: bool,
    pub vector_head: bool,
    pub wave_head: bool,
    pub subgroup_head: bool,
    pub head_rows: i32,
    pub gpu_timestamps: bool,
    pub parallel_norm: bool,
    pub s24_parallel_norm_profile_v1: bool,
}

impl Default for PerformanceSettings {
    fn default() -> Self {
        Self {
            profile: "portable".into(),
            split_k: 4,
            fast_head: false,
            gpu_conv_layer: false,
            cooperative_k5: false,
            specialized_mcg: false,
            gpu_greedy: false,
            gpu_attention_layer: false,
            ffn_k4_split: 0,
            ffn_k5_split: 0,
            layer_batch: 1,
            unroll2: false,
            fused_norm: false,
            subgroup_norm: false,
            exl3_multiwave: false,
            cooperative_k6: false,
            exl3_packed4: false,
            shuffle_hadamard: false,
            vector_head: false,
            wave_head: false,
            subgroup_head: false,
            head_rows: 4,
            gpu_timestamps: true,
            parallel_norm: false,
            s24_parallel_norm_profile_v1: false,
        }
    }
}

impl PerformanceSettings {
    /// Only Galaxy S24 Exynos SM-S921B has supplied on-device measurements. Other Xclipse,
    /// Snapdragon or Mali devices keep the portable profile.
    pub fn for_device(manufacturer: &str, model: &str) -> Self {
        if manufacturer.eq_ignore_ascii_case("samsung") && model == "SM-S921B" {
            let mut s = Self {
                profile: "s24-exynos-measured".into(),
                split_k: 8,
                ffn_k4_split: 4,
                layer_batch: 4,
                gpu_conv_layer: true,
                gpu_attention_layer: true,
                cooperative_k5: true,
                gpu_greedy: true,
                parallel_norm: true,
                gpu_timestamps: false,
                ..Self::default()
            };
            s.s24_parallel_norm_profile_v1 = false;
            s
        } else {
            Self::default()
        }
    }

    pub fn for_device_string(device: &str) -> Self {
        let (manufacturer, model) = device.split_once(' ').unwrap_or(("", device));
        Self::for_device(manufacturer, model)
    }

    /// Reads saved options over the device defaults. Explicit choices, including `false` and
    /// global (`0`), always win; invalid types are ignored. Then applies the one-time S24
    /// profile upgrade, replacing only `parallel_norm` and `gpu_timestamps`.
    pub fn from_saved(device: &str, saved: Option<&Value>) -> (Self, bool) {
        let mut s = Self::for_device_string(device);
        let mut migrated = false;
        if let Some(Value::Object(map)) = saved {
            let int = |k: &str, allowed: &[i32]| -> Option<i32> {
                map.get(k)
                    .and_then(Value::as_i64)
                    .and_then(|v| i32::try_from(v).ok())
                    .filter(|v| allowed.contains(v))
            };
            let flag = |k: &str| -> Option<bool> { map.get(k).and_then(Value::as_bool) };
            if let Some(v) = map.get("profile").and_then(Value::as_str)
                && !v.is_empty()
            {
                s.profile = v.to_string();
            }
            if let Some(v) = int("split_k", &[1, 2, 4, 8]) {
                s.split_k = v;
            }
            if let Some(v) = int("ffn_k4_split", &[0, 1, 2, 4, 8]) {
                s.ffn_k4_split = v;
            }
            if let Some(v) = int("ffn_k5_split", &[0, 1, 2, 4, 8]) {
                s.ffn_k5_split = v;
            }
            if let Some(v) = int("layer_batch", &[1, 2, 4, 8, 12, 24]) {
                s.layer_batch = v;
            }
            if let Some(v) = int("head_rows", &[1, 2, 4, 8]) {
                s.head_rows = v;
            }
            if let Some(v) = flag("fast_head") {
                s.fast_head = v;
            }
            if let Some(v) = flag("gpu_conv_layer") {
                s.gpu_conv_layer = v;
            }
            if let Some(v) = flag("cooperative_k5") {
                s.cooperative_k5 = v;
            }
            if let Some(v) = flag("specialized_mcg") {
                s.specialized_mcg = v;
            }
            if let Some(v) = flag("gpu_greedy") {
                s.gpu_greedy = v;
            }
            if let Some(v) = flag("gpu_attention_layer") {
                s.gpu_attention_layer = v;
            }
            if let Some(v) = flag("unroll2") {
                s.unroll2 = v;
            }
            if let Some(v) = flag("fused_norm") {
                s.fused_norm = v;
            }
            if let Some(v) = flag("subgroup_norm") {
                s.subgroup_norm = v;
            }
            if let Some(v) = flag("exl3_multiwave") {
                s.exl3_multiwave = v;
            }
            if let Some(v) = flag("cooperative_k6") {
                s.cooperative_k6 = v;
            }
            if let Some(v) = flag("exl3_packed4") {
                s.exl3_packed4 = v;
            }
            if let Some(v) = flag("shuffle_hadamard") {
                s.shuffle_hadamard = v;
            }
            if let Some(v) = flag("vector_head") {
                s.vector_head = v;
            }
            if let Some(v) = flag("wave_head") {
                s.wave_head = v;
            }
            if let Some(v) = flag("subgroup_head") {
                s.subgroup_head = v;
            }
            if let Some(v) = flag("gpu_timestamps") {
                s.gpu_timestamps = v;
            }
            if let Some(v) = flag("parallel_norm") {
                s.parallel_norm = v;
            }
            if let Some(v) = flag(S24_MIGRATION) {
                s.s24_parallel_norm_profile_v1 = v;
            }
        }
        if s.profile == "s24-exynos-measured" && !s.s24_parallel_norm_profile_v1 {
            s.parallel_norm = true;
            s.gpu_timestamps = false;
            s.s24_parallel_norm_profile_v1 = true;
            migrated = true;
        }
        (s, migrated)
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AppPrefs {
    pub theme: ThemePref,
    pub performance: PerformanceSettings,
    pub local_model: Option<String>,
    pub remote_url: Option<String>,
    pub remote_token: Option<String>,
}

impl AppPrefs {
    pub fn load(device: &str, path: &Path) -> (Self, bool) {
        let raw = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let mut migrated = false;
        let theme = raw
            .as_ref()
            .and_then(|v| v.get("theme"))
            .and_then(Value::as_str)
            .and_then(|s| match s {
                "dark" => Some(ThemePref::Dark),
                "light" => Some(ThemePref::Light),
                "system" => Some(ThemePref::System),
                _ => None,
            })
            .unwrap_or_default();
        let (performance, perf_migrated) = PerformanceSettings::from_saved(
            device,
            raw.as_ref().and_then(|v| v.get("performance")),
        );
        migrated |= perf_migrated;
        let text = |key: &str| -> Option<String> {
            raw.as_ref()
                .and_then(|v| v.get(key))
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
        };
        let prefs = Self {
            theme,
            performance,
            local_model: text("local_model"),
            remote_url: text("remote_url"),
            remote_token: text("remote_token"),
        };
        (prefs, migrated)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut map = Map::new();
        map.insert(
            "theme".into(),
            json!(match self.theme {
                ThemePref::System => "system",
                ThemePref::Dark => "dark",
                ThemePref::Light => "light",
            }),
        );
        map.insert("performance".into(), self.performance.to_value());
        if let Some(v) = &self.local_model {
            map.insert("local_model".into(), json!(v));
        }
        if let Some(v) = &self.remote_url {
            map.insert("remote_url".into(), json!(v));
        }
        if let Some(v) = &self.remote_token {
            map.insert("remote_token".into(), json!(v));
        }
        let bytes = serde_json::to_vec_pretty(&Value::Object(map)).map_err(|e| e.to_string())?;
        let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }
}

impl Default for AppPrefs {
    fn default() -> Self {
        Self {
            theme: ThemePref::System,
            performance: PerformanceSettings::default(),
            local_model: None,
            remote_url: None,
            remote_token: None,
        }
    }
}

pub fn settings_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join(FILE_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measured_s24_gets_requested_profile() {
        let s = PerformanceSettings::for_device("Samsung", "SM-S921B");
        assert_eq!(s.split_k, 8);
        assert_eq!(s.ffn_k4_split, 4);
        assert_eq!(s.layer_batch, 4);
        assert!(s.gpu_conv_layer);
        assert!(s.gpu_attention_layer);
        assert!(s.cooperative_k5);
        assert!(s.gpu_greedy);
        assert!(s.parallel_norm);
        assert!(!s.gpu_timestamps);
        assert_eq!(s.profile, "s24-exynos-measured");
    }

    #[test]
    fn unmeasured_devices_keep_portable_defaults() {
        for (maker, model) in [
            ("samsung", "SM-S921U"),
            ("samsung", "SM-S926B"),
            ("other", "SM-S921B"),
            ("", ""),
        ] {
            assert_eq!(
                PerformanceSettings::for_device(maker, model),
                PerformanceSettings::default()
            );
        }
    }

    #[test]
    fn existing_choices_are_not_overwritten() {
        let saved = json!({
            "split_k": 2, "ffn_k4_split": 0, "layer_batch": 1,
            "gpu_conv_layer": false, "gpu_attention_layer": false,
            "cooperative_k5": false, "gpu_greedy": false,
            S24_MIGRATION: true
        });
        let (s, _) = PerformanceSettings::from_saved("Samsung SM-S921B", Some(&saved));
        assert_eq!(s.split_k, 2);
        assert_eq!(s.ffn_k4_split, 0);
        assert_eq!(s.layer_batch, 1);
        assert!(!s.gpu_conv_layer);
        assert!(!s.gpu_attention_layer);
        assert!(!s.cooperative_k5);
        assert!(!s.gpu_greedy);
        // The marker was already set: the migration does not rewrite later choices; the S24
        // device defaults still seed the two options that were not saved explicitly.
        assert!(s.parallel_norm);
        assert!(!s.gpu_timestamps);
        assert_eq!(
            PerformanceSettings::from_saved("Samsung SM-S921B", None)
                .0
                .split_k,
            8
        );
    }

    #[test]
    fn s24_migration_replaces_only_two_options_once() {
        let old = json!({
            "parallel_norm": false, "gpu_timestamps": true, "wave_head": true, "split_k": 2
        });
        let (first, migrated) = PerformanceSettings::from_saved("Samsung SM-S921B", Some(&old));
        assert!(migrated);
        assert!(first.parallel_norm);
        assert!(!first.gpu_timestamps);
        assert!(first.wave_head);
        assert_eq!(first.split_k, 2);
        assert!(first.s24_parallel_norm_profile_v1);
        // Re-saving the explicit choices after the migration is not rewritten on the next load.
        let mut saved = first.to_value();
        saved["parallel_norm"] = json!(false);
        saved["gpu_timestamps"] = json!(true);
        let (second, migrated) = PerformanceSettings::from_saved("Samsung SM-S921B", Some(&saved));
        assert!(!migrated);
        assert!(!second.parallel_norm);
        assert!(second.gpu_timestamps);
    }

    #[test]
    fn prefs_round_trip_and_tolerate_corruption() {
        let dir = std::env::temp_dir().join(format!(
            "rune-prefs-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = settings_path(&dir);
        let mut p = AppPrefs {
            theme: ThemePref::Dark,
            local_model: Some("/models/lfm3".into()),
            remote_url: Some("http://192.168.1.20:47831".into()),
            remote_token: Some("abc".into()),
            ..Default::default()
        };
        p.performance.wave_head = true;
        p.save(&path).unwrap();
        let (loaded, migrated) = AppPrefs::load("Other Device", &path);
        assert!(!migrated);
        assert_eq!(loaded, p);
        std::fs::write(&path, "{not json").unwrap();
        let (broken, migrated) = AppPrefs::load("Samsung SM-S921B", &path);
        assert!(
            migrated,
            "defaults with a fresh S24 profile apply the migration once"
        );
        assert_eq!(broken.performance.split_k, 8);
        assert_eq!(broken.theme, ThemePref::System);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
