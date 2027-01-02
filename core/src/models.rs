use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Instance {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub group: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: String,
    pub account_id: Option<String>,
    pub java_path: Option<String>,
    pub min_ram_mb: u32,
    pub max_ram_mb: u32,
    pub jvm_args: String,
    pub window_width: u32,
    pub window_height: u32,
    pub use_nvidia_gpu: bool,
    pub notes: String,
    pub created_at: i64,
    pub last_played: Option<i64>,
    pub play_time_secs: u64,
    pub launch_count: u32,
    pub pre_launch: String,
    pub post_exit: String,
    pub override_global_ram: bool,
    pub override_global_java: bool,
    pub override_global_gc: bool,
    pub override_global_hooks: bool,
}

impl Default for Instance {
    fn default() -> Self {
        Instance {
            id: String::new(),
            name: String::new(),
            icon: "#2f6b45".into(),
            group: String::new(),
            mc_version: String::new(),
            loader: "vanilla".into(),
            loader_version: String::new(),
            account_id: None,
            java_path: None,
            min_ram_mb: 512,
            max_ram_mb: 4096,
            jvm_args: String::new(),
            window_width: 0,
            window_height: 0,
            use_nvidia_gpu: false,
            notes: String::new(),
            created_at: 0,
            last_played: None,
            play_time_secs: 0,
            launch_count: 0,
            pre_launch: String::new(),
            post_exit: String::new(),
            override_global_ram: false,
            override_global_java: false,
            override_global_gc: false,
            override_global_hooks: false,
        }
    }
}

pub fn default_optical_preset() -> String {
    "Obsidian".into()
}

pub fn default_ior() -> f32 {
    1.45
}

pub fn default_glass_thickness() -> f32 {
    24.0
}

pub fn default_dispersion() -> f32 {
    0.45
}

pub fn default_corner_tension() -> f32 {
    0.35
}

pub fn default_knob_shape() -> String {
    "Pill Drop".into()
}

pub fn default_perf_mode() -> String {
    "Eco Smart".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub accent: String,
    /// Separate color for the faded opposite-corner glassmorphism rim & sheen glow
    pub glass_glow: String,
    pub background_image: Option<String>,
    pub background_blur: u32,
    pub grid_density: String,
    pub lite_mode: bool,
    pub groups: Vec<String>,
    pub default_min_ram_mb: u32,
    pub default_max_ram_mb: u32,
    pub close_on_launch: bool,
    /// Terminate all running game instances when the launcher closes
    pub close_games_on_exit: bool,
    /// Azure application (client) ID used for Microsoft sign-in
    pub ms_client_id: String,
    /// Optional CurseForge Core API key (from console.curseforge.com)
    pub curseforge_api_key: String,
    /// Download launcher updates in the background as soon as they are found
    pub auto_update: bool,
    /// Percentage of host CPU cores allocated to Minecraft (10..=100, works on all versions/loaders)
    pub cpu_cores_pct: u8,
    /// Request elevated OS process/I/O priority when launching Minecraft
    pub game_high_priority: bool,
    /// Liquid Glass optical preset name
    #[serde(default = "default_optical_preset")]
    pub optical_preset: String,
    /// Refractive index (IOR) for glass lens distortion (1.00..=2.50)
    #[serde(default = "default_ior")]
    pub ior: f32,
    /// Glass layer thickness in logical pixels (8.0..=60.0)
    #[serde(default = "default_glass_thickness")]
    pub glass_thickness: f32,
    /// Chromatic dispersion prism halo intensity (0.0..=1.50)
    #[serde(default = "default_dispersion")]
    pub dispersion: f32,
    /// Corner contour tension curve (0.0..=1.0)
    #[serde(default = "default_corner_tension")]
    pub corner_tension: f32,
    /// Control knob shape ("Pill Drop" or "Circle Lens")
    #[serde(default = "default_knob_shape")]
    pub knob_shape: String,
    /// Render cadence mode ("Ultra 60Hz", "Eco Smart", or "Low Spec")
    #[serde(default = "default_perf_mode")]
    pub perf_mode: String,
    /// Show full startup, closing, and instance launch loading screens
    #[serde(default = "default_true")]
    pub launch_animations: bool,
    /// Set true after completing or skipping the first-run onboarding wizard
    #[serde(default)]
    pub onboarding_done: bool,
}

fn default_true() -> bool {
    true
}

impl Settings {
    /// Clamps numeric optical parameters to their supported ranges and normalizes enum strings.
    pub fn clamp_optics(&mut self) {
        self.ior = if self.ior.is_finite() { self.ior.clamp(1.00, 2.50) } else { default_ior() };
        self.glass_thickness = if self.glass_thickness.is_finite() {
            self.glass_thickness.clamp(8.0, 60.0)
        } else {
            default_glass_thickness()
        };
        self.dispersion = if self.dispersion.is_finite() {
            self.dispersion.clamp(0.0, 1.50)
        } else {
            default_dispersion()
        };
        self.corner_tension = if self.corner_tension.is_finite() {
            self.corner_tension.clamp(0.0, 1.0)
        } else {
            default_corner_tension()
        };
        if !matches!(self.knob_shape.as_str(), "Pill Drop" | "Circle Lens") {
            self.knob_shape = default_knob_shape();
        }
        if !matches!(self.perf_mode.as_str(), "Ultra 60Hz" | "Eco Smart" | "Low Spec") {
            self.perf_mode = default_perf_mode();
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "sm-night".into(),
            accent: "#4ade80".into(),
            glass_glow: "#ffffff".into(),
            background_image: None,
            background_blur: 12,
            grid_density: "comfortable".into(),
            lite_mode: false,
            groups: vec![
                "Survival".into(),
                "Modpacks".into(),
                "PvP / Testing".into(),
            ],
            default_min_ram_mb: 512,
            default_max_ram_mb: 4096,
            close_on_launch: false,
            close_games_on_exit: false,
            ms_client_id: String::new(),
            curseforge_api_key: String::new(),
            auto_update: true,
            cpu_cores_pct: 100,
            game_high_priority: false,
            optical_preset: default_optical_preset(),
            ior: default_ior(),
            glass_thickness: default_glass_thickness(),
            dispersion: default_dispersion(),
            corner_tension: default_corner_tension(),
            knob_shape: default_knob_shape(),
            perf_mode: default_perf_mode(),
            launch_animations: true,
            onboarding_done: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub username: String,
    pub uuid: String,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountStore {
    pub accounts: Vec<Account>,
    pub active: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionEntry {
    pub id: String,
    pub kind: String,
    pub release_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaInstall {
    pub path: String,
    pub version: String,
    pub major: u32,
    pub vendor: String,
    pub arch: String,
    pub managed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub task: String,
    pub stage: String,
    pub current: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub instance_id: String,
    pub level: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameState {
    pub instance_id: String,
    pub state: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoaderVersion {
    pub version: String,
    pub stable: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_settings_json_deserializes_with_liquid_glass_defaults() {
        let legacy = r##"{
            "theme": "sm-night",
            "accent": "#38bdf8",
            "glassGlow": "#ffffff",
            "backgroundBlur": 12,
            "gridDensity": "compact",
            "liteMode": false,
            "defaultMinRamMb": 1024,
            "defaultMaxRamMb": 4096,
            "closeOnLaunch": true,
            "autoUpdate": true,
            "cpuCoresPct": 75,
            "gameHighPriority": true
        }"##;
        let s: Settings = serde_json::from_str(legacy).expect("legacy settings should parse");
        assert_eq!(s.accent, "#38bdf8");
        assert_eq!(s.grid_density, "compact");
        assert_eq!(s.default_min_ram_mb, 1024);
        assert_eq!(s.cpu_cores_pct, 75);
        assert!(s.game_high_priority);
        assert_eq!(s.optical_preset, "Obsidian");
        assert!((s.ior - 1.45).abs() < 1e-6);
        assert!((s.glass_thickness - 24.0).abs() < 1e-6);
        assert!((s.dispersion - 0.45).abs() < 1e-6);
        assert!((s.corner_tension - 0.35).abs() < 1e-6);
        assert_eq!(s.knob_shape, "Pill Drop");
        assert_eq!(s.perf_mode, "Eco Smart");
    }

    #[test]
    fn liquid_glass_settings_round_trip_and_clamp() {
        let mut s = Settings {
            optical_preset: "Daylight".into(),
            ior: 1.82,
            glass_thickness: 42.0,
            dispersion: 1.15,
            corner_tension: 0.85,
            knob_shape: "Circle Lens".into(),
            perf_mode: "Ultra 60Hz".into(),
            ..Settings::default()
        };
        s.clamp_optics();
        let json = serde_json::to_string(&s).expect("serialize settings");
        assert!(json.contains("\"opticalPreset\":\"Daylight\""));
        assert!(json.contains("\"glassThickness\":42.0"));
        assert!(json.contains("\"cornerTension\":0.85"));
        assert!(json.contains("\"knobShape\":\"Circle Lens\""));
        assert!(json.contains("\"perfMode\":\"Ultra 60Hz\""));

        let decoded: Settings = serde_json::from_str(&json).expect("round-trip settings");
        assert_eq!(decoded.optical_preset, "Daylight");
        assert!((decoded.ior - 1.82).abs() < 1e-5);
        assert!((decoded.glass_thickness - 42.0).abs() < 1e-5);
        assert!((decoded.dispersion - 1.15).abs() < 1e-5);
        assert!((decoded.corner_tension - 0.85).abs() < 1e-5);
        assert_eq!(decoded.knob_shape, "Circle Lens");
        assert_eq!(decoded.perf_mode, "Ultra 60Hz");

        let mut out_of_range = Settings {
            ior: 9.0,
            glass_thickness: 2.0,
            dispersion: -1.0,
            corner_tension: 3.0,
            knob_shape: "Square".into(),
            perf_mode: "Turbo".into(),
            ..Settings::default()
        };
        out_of_range.clamp_optics();
        assert!((out_of_range.ior - 2.50).abs() < 1e-6);
        assert!((out_of_range.glass_thickness - 8.0).abs() < 1e-6);
        assert!((out_of_range.dispersion - 0.0).abs() < 1e-6);
        assert!((out_of_range.corner_tension - 1.0).abs() < 1e-6);
        assert_eq!(out_of_range.knob_shape, "Pill Drop");
        assert_eq!(out_of_range.perf_mode, "Eco Smart");
    }
}
