use anyhow::Context as _;
use chrono::Local;
use chrono::Timelike;
use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

pub const DEFAULT_SERIAL_PORT: &str = "";
pub const MAX_LEDS: u16 = 300;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AnimationMode {
    Static,
    Fade,
    Fire,
    Chase,
}

impl AnimationMode {
    pub fn label(self) -> &'static str {
        match self {
            AnimationMode::Static => "Статика",
            AnimationMode::Fade => "Пульс",
            AnimationMode::Fire => "Огонь",
            AnimationMode::Chase => "Бег",
        }
    }

    pub fn protocol_value(self) -> u8 {
        match self {
            AnimationMode::Static => 0,
            AnimationMode::Fade => 1,
            AnimationMode::Fire => 2,
            AnimationMode::Chase => 3,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScheduleSettings {
    pub enabled: bool,
    pub on_hour: u8,
    pub on_minute: u8,
    pub off_hour: u8,
    pub off_minute: u8,
}

impl Default for ScheduleSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            on_hour: 18,
            on_minute: 0,
            off_hour: 23,
            off_minute: 30,
        }
    }
}

impl ScheduleSettings {
    pub fn active_now(&self) -> bool {
        if !self.enabled {
            return false;
        }

        let current = Local::now();
        let current_minutes = current.hour() as i32 * 60 + current.minute() as i32;
        self.is_active_at_minutes(current_minutes)
    }

    fn is_active_at_minutes(&self, current_minutes: i32) -> bool {
        let start = self.on_hour as i32 * 60 + self.on_minute as i32;
        let end = self.off_hour as i32 * 60 + self.off_minute as i32;

        is_time_in_range(current_minutes, start, end)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersistedSettings {
    pub serial_port: String,
    pub power: bool,
    pub brightness: u8,
    pub color: RgbColor,
    pub mode: AnimationMode,
    pub speed: u8,
    pub led_count: u16,
    pub schedule: ScheduleSettings,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            serial_port: DEFAULT_SERIAL_PORT.to_string(),
            power: false,
            brightness: 160,
            color: RgbColor::new(255, 180, 96),
            mode: AnimationMode::Static,
            speed: 128,
            led_count: 30,
            schedule: ScheduleSettings::default(),
        }
    }
}

impl PersistedSettings {
    pub fn clamp(&mut self) {
        self.brightness = self.brightness.clamp(1, 255);
        self.speed = self.speed.clamp(1, 255);
        self.led_count = self.led_count.clamp(1, MAX_LEDS);
        self.schedule.on_hour = self.schedule.on_hour.clamp(0, 23);
        self.schedule.off_hour = self.schedule.off_hour.clamp(0, 23);
        self.schedule.on_minute = self.schedule.on_minute.clamp(0, 59);
        self.schedule.off_minute = self.schedule.off_minute.clamp(0, 59);
    }
}

#[derive(Debug, Clone)]
pub struct DeviceStatus {
    pub connected: bool,
    pub last_error: Option<String>,
    pub last_seen: Option<String>,
    pub banner: Option<String>,
}

impl Default for DeviceStatus {
    fn default() -> Self {
        Self {
            connected: false,
            last_error: Some("device not connected".to_string()),
            last_seen: None,
            banner: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct FirmwareStatus {
    pub target_port: Option<String>,
    pub detected_message: Option<String>,
    pub flash_recommended: bool,
    pub flashing: bool,
    pub flash_result: Option<String>,
    pub flash_result_pending: bool,
    pub auto_prompt_pending: bool,
    pub prompt_suppressed: bool,
}

#[derive(Debug, Clone)]
pub struct RuntimeState {
    pub device: DeviceStatus,
    pub firmware: FirmwareStatus,
    pub window_visible: bool,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            device: DeviceStatus::default(),
            firmware: FirmwareStatus::default(),
            window_visible: true,
        }
    }
}

#[derive(Debug, Clone)]
pub enum DeviceCommand {
    Apply(PersistedSettings),
}

#[derive(Debug, Clone)]
pub enum UiCommand {
    ShowWindow,
    HideWindow,
    Quit,
}

pub struct SharedState {
    settings_path: PathBuf,
    ui_tx: Mutex<Option<Sender<UiCommand>>>,
    state: Mutex<SharedStateInner>,
}

#[derive(Debug, Clone)]
pub struct SharedStateInner {
    pub settings: PersistedSettings,
    pub runtime: RuntimeState,
}

pub trait AppShared {
    fn settings(&self) -> PersistedSettings;
    fn runtime(&self) -> RuntimeState;
    fn mutate<F, T>(&self, updater: F) -> T
    where
        F: FnOnce(&mut SharedStateInner) -> T;
    fn persist(&self) -> anyhow::Result<()>;
    fn request_device_apply(&self, tx: &Sender<DeviceCommand>);
    fn request_quit_with_power_off(&self, tx: &Sender<DeviceCommand>);
    fn set_ui_sender(&self, tx: Sender<UiCommand>);
}

impl SharedState {
    pub fn load() -> anyhow::Result<Self> {
        let path = settings_path()?;
        let legacy_path = legacy_settings_path()?;
        let settings_source = if path.exists() {
            path.clone()
        } else if legacy_path.exists() {
            legacy_path
        } else {
            path.clone()
        };
        let settings = if settings_source.exists() {
            let raw = fs::read_to_string(&settings_source)
                .with_context(|| format!("failed to read {}", settings_source.display()))?;
            serde_json::from_str::<PersistedSettings>(&raw)
                .with_context(|| format!("failed to parse {}", settings_source.display()))?
        } else {
            PersistedSettings::default()
        };

        let mut settings = settings;
        settings.clamp();

        Ok(Self {
            settings_path: path,
            ui_tx: Mutex::new(None),
            state: Mutex::new(SharedStateInner {
                settings,
                runtime: RuntimeState::default(),
            }),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, SharedStateInner> {
        self.state.lock().expect("shared state poisoned")
    }

    pub fn show_window(&self) {
        self.lock().runtime.window_visible = true;
        if let Some(tx) = self.ui_tx.lock().expect("ui channel poisoned").clone() {
            let _ = tx.send(UiCommand::ShowWindow);
        }
    }

    pub fn hide_window(&self) {
        self.lock().runtime.window_visible = false;
        if let Some(tx) = self.ui_tx.lock().expect("ui channel poisoned").clone() {
            let _ = tx.send(UiCommand::HideWindow);
        }
    }
}

impl AppShared for Arc<SharedState> {
    fn settings(&self) -> PersistedSettings {
        self.lock().settings.clone()
    }

    fn runtime(&self) -> RuntimeState {
        self.lock().runtime.clone()
    }

    fn mutate<F, T>(&self, updater: F) -> T
    where
        F: FnOnce(&mut SharedStateInner) -> T,
    {
        let mut state = self.lock();
        let output = updater(&mut state);
        state.settings.clamp();
        output
    }

    fn persist(&self) -> anyhow::Result<()> {
        let snapshot = self.settings();
        let path = self.as_ref().settings_path.clone();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        fs::write(&path, serde_json::to_string_pretty(&snapshot)?)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(())
    }

    fn request_device_apply(&self, tx: &Sender<DeviceCommand>) {
        let _ = tx.send(DeviceCommand::Apply(self.settings()));
    }

    fn request_quit_with_power_off(&self, tx: &Sender<DeviceCommand>) {
        self.mutate(|state| state.settings.power = false);
        let _ = self.persist();
        self.request_device_apply(tx);

        let ui_tx = self.ui_tx.lock().expect("ui channel poisoned").clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            if let Some(tx) = ui_tx {
                let _ = tx.send(UiCommand::Quit);
            }
        });
    }

    fn set_ui_sender(&self, tx: Sender<UiCommand>) {
        *self.ui_tx.lock().expect("ui channel poisoned") = Some(tx);
    }
}

fn settings_path() -> anyhow::Result<PathBuf> {
    let config_dir = dirs::config_dir().context("config directory is unavailable")?;
    Ok(config_dir.join("lumosbacklight").join("settings.json"))
}

fn legacy_settings_path() -> anyhow::Result<PathBuf> {
    let config_dir = dirs::config_dir().context("config directory is unavailable")?;
    Ok(config_dir
        .join("screen-backlight-desktop")
        .join("settings.json"))
}

fn is_time_in_range(current_minutes: i32, start: i32, end: i32) -> bool {
    if start == end {
        return false;
    }

    if start < end {
        current_minutes >= start && current_minutes < end
    } else {
        current_minutes >= start || current_minutes < end
    }
}

#[cfg(test)]
mod tests {
    use super::{is_time_in_range, PersistedSettings, ScheduleSettings, MAX_LEDS};

    #[test]
    fn clamp_limits_numeric_fields() {
        let mut settings = PersistedSettings {
            brightness: 0,
            speed: 0,
            led_count: MAX_LEDS + 50,
            schedule: ScheduleSettings {
                enabled: true,
                on_hour: 42,
                on_minute: 88,
                off_hour: 99,
                off_minute: 77,
            },
            ..PersistedSettings::default()
        };

        settings.clamp();

        assert_eq!(settings.brightness, 1);
        assert_eq!(settings.speed, 1);
        assert_eq!(settings.led_count, MAX_LEDS);
        assert_eq!(settings.schedule.on_hour, 23);
        assert_eq!(settings.schedule.on_minute, 59);
        assert_eq!(settings.schedule.off_hour, 23);
        assert_eq!(settings.schedule.off_minute, 59);
    }

    #[test]
    fn time_range_handles_day_window() {
        let start = 8 * 60;
        let end = 22 * 60;

        assert!(is_time_in_range(12 * 60, start, end));
        assert!(is_time_in_range(8 * 60, start, end));
        assert!(!is_time_in_range(22 * 60, start, end));
        assert!(!is_time_in_range(7 * 60 + 59, start, end));
    }

    #[test]
    fn time_range_handles_overnight_window() {
        let start = 22 * 60;
        let end = 6 * 60;

        assert!(is_time_in_range(23 * 60, start, end));
        assert!(is_time_in_range(2 * 60, start, end));
        assert!(!is_time_in_range(12 * 60, start, end));
    }

    #[test]
    fn time_range_disables_zero_length_window() {
        let point = 18 * 60;
        assert!(!is_time_in_range(point, point, point));
    }
}
