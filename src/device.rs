use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use chrono::Local;
use crossbeam_channel::{Receiver, RecvTimeoutError};
use serialport::{available_ports, ClearBuffer, SerialPort, SerialPortType};

use crate::flash::{expected_firmware_line, EXPECTED_FIRMWARE_ID, EXPECTED_FIRMWARE_VERSION};
use crate::state::{AppShared, DeviceCommand, DeviceStatus, PersistedSettings, SharedState};

pub fn spawn_device_thread(
    shared: Arc<SharedState>,
    rx: Receiver<DeviceCommand>,
) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name("device-worker".to_string())
        .spawn(move || device_loop(shared, rx))
        .expect("failed to spawn device worker")
}

fn device_loop(shared: Arc<SharedState>, rx: Receiver<DeviceCommand>) {
    let mut current_port = String::new();
    let mut device: Option<DeviceConnection> = None;
    let Some(mut settings) = recv_latest_settings(&rx) else {
        return;
    };

    loop {
        if shared.runtime().firmware.flashing {
            device = None;
            shared.mutate(|state| {
                state.runtime.device.connected = false;
                state.runtime.device.last_error = Some("Идёт прошивка Arduino".to_string());
            });
            match recv_latest_settings_timeout(&rx, Duration::from_secs(1)) {
                Ok(Some(next)) => settings = next,
                Ok(None) => break,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            }
            continue;
        }

        if current_port != settings.serial_port {
            device = None;
            current_port = settings.serial_port.clone();
        }

        if device.is_none() {
            device = match resolve_connection(&shared, &settings.serial_port) {
                OpenOutcome::Compatible {
                    connection,
                    resolved_port,
                    detected_line,
                } => {
                    if resolved_port != settings.serial_port {
                        shared.mutate(|state| state.settings.serial_port = resolved_port.clone());
                        let _ = shared.persist();
                    }
                    current_port = resolved_port;
                    shared.mutate(|state| {
                        state.runtime.device.connected = true;
                        state.runtime.device.last_error = None;
                        state.runtime.device.banner = connection.banner.clone();
                        state.runtime.device.last_seen = Some(timestamp_now());
                        state.runtime.firmware.target_port = Some(current_port.clone());
                        state.runtime.firmware.detected_message = Some(detected_line);
                        state.runtime.firmware.flash_recommended = false;
                        state.runtime.firmware.auto_prompt_pending = false;
                        state.runtime.firmware.prompt_suppressed = false;
                    });
                    Some(connection)
                }
                OpenOutcome::Incompatible { port, message } => {
                    current_port = port.clone();
                    shared.mutate(|state| {
                        state.runtime.device = DeviceStatus {
                            connected: false,
                            last_error: Some(message.clone()),
                            last_seen: state.runtime.device.last_seen.clone(),
                            banner: state.runtime.device.banner.clone(),
                        };
                        let should_prompt = !state.runtime.firmware.prompt_suppressed
                            || state.runtime.firmware.target_port.as_deref() != Some(port.as_str());
                        state.runtime.firmware.target_port = Some(port);
                        state.runtime.firmware.detected_message = Some(message);
                        state.runtime.firmware.flash_recommended = true;
                        state.runtime.firmware.auto_prompt_pending = should_prompt;
                        state.runtime.firmware.flash_result = None;
                        state.runtime.firmware.flash_result_pending = false;
                    });
                    None
                }
                OpenOutcome::Missing(error) => {
                    shared.mutate(|state| {
                        state.runtime.device = DeviceStatus {
                            connected: false,
                            last_error: Some(error),
                            last_seen: state.runtime.device.last_seen.clone(),
                            banner: state.runtime.device.banner.clone(),
                        };
                        state.runtime.firmware.target_port = None;
                        state.runtime.firmware.detected_message = None;
                        state.runtime.firmware.flash_recommended = false;
                        state.runtime.firmware.auto_prompt_pending = false;
                        state.runtime.firmware.prompt_suppressed = false;
                    });
                    None
                }
            };
        }

        if let Some(connection) = device.as_mut() {
            match connection.apply(&settings) {
                Ok(()) => {
                    shared.mutate(|state| {
                        state.runtime.device.connected = true;
                        state.runtime.device.last_error = None;
                        state.runtime.device.last_seen = Some(timestamp_now());
                    });
                }
                Err(error) => {
                    let should_reopen = connection.should_reopen(&error);
                    shared.mutate(|state| {
                        state.runtime.device.connected = !should_reopen;
                        state.runtime.device.last_error = Some(error.to_string());
                    });
                    if should_reopen {
                        device = None;
                    }
                }
            }
        }

        let should_retry = device.is_none() && !shared.runtime().firmware.flash_recommended;
        if should_retry {
            match recv_latest_settings_timeout(&rx, Duration::from_secs(2)) {
                Ok(Some(next)) => settings = next,
                Ok(None) => break,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            let Some(next) = recv_latest_settings(&rx) else {
                break;
            };
            settings = next;
        }
    }
}

enum OpenOutcome {
    Compatible {
        connection: DeviceConnection,
        resolved_port: String,
        detected_line: String,
    },
    Incompatible {
        port: String,
        message: String,
    },
    Missing(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProbeFailureKind {
    Incompatible,
    Transient,
}

fn resolve_connection(_shared: &Arc<SharedState>, preferred_port: &str) -> OpenOutcome {
    let mut last_error = None;
    let mut incompatible = None;

    for candidate in candidate_ports(preferred_port) {
        match DeviceConnection::open(&candidate) {
            Ok(mut connection) => match connection.probe_identity() {
                Ok(detected_line) => {
                    return OpenOutcome::Compatible {
                        connection,
                        resolved_port: candidate,
                        detected_line,
                    }
                }
                Err(error) => {
                    let reason = error.to_string();
                    if probe_failure_kind(&reason) == ProbeFailureKind::Incompatible
                        && incompatible.is_none()
                    {
                        incompatible = Some((candidate, reason));
                    } else {
                        last_error = Some(reason);
                    }
                }
            },
            Err(error) => last_error = Some(error.to_string()),
        }
    }

    if let Some((port, reason)) = incompatible {
        return OpenOutcome::Incompatible {
            port: port.clone(),
            message: format!(
                "Найдена Arduino на {}, но прошивка не подходит. Ожидается {}. {}",
                port,
                expected_firmware_line(),
                reason
            ),
        };
    }

    OpenOutcome::Missing(
        last_error.unwrap_or_else(|| "совместимое устройство не найдено".to_string()),
    )
}

fn candidate_ports(preferred_port: &str) -> Vec<String> {
    let mut ports = Vec::new();
    push_unique(&mut ports, preferred_port);

    let mut usb_candidates = Vec::new();
    let mut likely_serial = Vec::new();
    let mut others = Vec::new();

    if let Ok(entries) = available_ports() {
        for entry in entries {
            let name = entry.port_name;
            match entry.port_type {
                SerialPortType::UsbPort(_) => push_unique(&mut usb_candidates, &name),
                _ if is_likely_serial_path(&name) => push_unique(&mut likely_serial, &name),
                _ => push_unique(&mut others, &name),
            }
        }
    }

    for port in usb_candidates {
        push_unique(&mut ports, &port);
    }
    for port in likely_serial {
        push_unique(&mut ports, &port);
    }
    for port in others {
        push_unique(&mut ports, &port);
    }

    ports
}

fn is_likely_serial_path(path: &str) -> bool {
    path.contains("ttyUSB")
        || path.contains("ttyACM")
        || path.contains("usbmodem")
        || path.contains("usbserial")
}

fn push_unique(target: &mut Vec<String>, value: &str) {
    let trimmed = value.trim();
    if trimmed.is_empty() || target.iter().any(|existing| existing == trimmed) {
        return;
    }
    target.push(trimmed.to_string());
}

fn probe_failure_kind(message: &str) -> ProbeFailureKind {
    if message.contains("обнаружена другая прошивка")
        || message.contains("обнаружена старая прошивка без версии")
    {
        ProbeFailureKind::Incompatible
    } else {
        ProbeFailureKind::Transient
    }
}

fn recv_latest_settings(rx: &Receiver<DeviceCommand>) -> Option<PersistedSettings> {
    let DeviceCommand::Apply(mut settings) = rx.recv().ok()?;
    while let Ok(DeviceCommand::Apply(next)) = rx.try_recv() {
        settings = next;
    }
    Some(settings)
}

fn recv_latest_settings_timeout(
    rx: &Receiver<DeviceCommand>,
    timeout: Duration,
) -> Result<Option<PersistedSettings>, RecvTimeoutError> {
    let DeviceCommand::Apply(mut settings) = rx.recv_timeout(timeout)?;
    while let Ok(DeviceCommand::Apply(next)) = rx.try_recv() {
        settings = next;
    }
    Ok(Some(settings))
}

struct DeviceConnection {
    port: Box<dyn SerialPort>,
    banner: Option<String>,
    read_buffer: Vec<u8>,
}

impl DeviceConnection {
    fn open(path: &str) -> anyhow::Result<Self> {
        let port = serialport::new(path, 115_200)
            .timeout(Duration::from_millis(120))
            .preserve_dtr_on_open()
            .open()
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;

        let _ = port.clear(ClearBuffer::All);
        thread::sleep(Duration::from_millis(2300));
        let mut connection = Self {
            port,
            banner: None,
            read_buffer: Vec::with_capacity(128),
        };
        let _ = connection.drain_input(Duration::from_millis(250));
        connection.banner = connection
            .read_meaningful_line(Duration::from_millis(900))
            .ok()
            .flatten();

        Ok(connection)
    }

    fn apply(&mut self, settings: &PersistedSettings) -> anyhow::Result<()> {
        let command = format!(
            "SET {} {} {} {} {} {} {} {}\n",
            if settings.power { 1 } else { 0 },
            settings.brightness,
            settings.color.r,
            settings.color.g,
            settings.color.b,
            settings.mode.protocol_value(),
            settings.speed,
            settings.led_count
        );

        for attempt in 0..3 {
            if attempt > 0 {
                self.resync();
                thread::sleep(Duration::from_millis(120));
            }

            self.port
                .write_all(command.as_bytes())
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;
            self.port
                .flush()
                .map_err(|error| anyhow::anyhow!(error.to_string()))?;

            match self.wait_for_apply_ack(Duration::from_millis(800)) {
                Ok(()) => return Ok(()),
                Err(error) if attempt < 2 => {
                    let _ = error;
                }
                Err(error) => return Err(error),
            }
        }

        Err(anyhow::anyhow!("device did not acknowledge settings"))
    }

    fn probe_identity(&mut self) -> anyhow::Result<String> {
        self.resync();
        self.port
            .write_all(b"INFO\n")
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;
        self.port
            .flush()
            .map_err(|error| anyhow::anyhow!(error.to_string()))?;

        let deadline = Instant::now() + Duration::from_millis(900);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(anyhow::anyhow!("таймаут проверки прошивки"));
            }

            match self.read_line(remaining)? {
                Some(response) if is_expected_firmware_line(&response) => return Ok(response),
                Some(response)
                    if response.is_empty()
                        || response.starts_with("READY")
                        || response.starts_with("PONG") => {}
                Some(response) if response.starts_with("INFO ") => {
                    return Err(anyhow::anyhow!(format!(
                        "обнаружена другая прошивка: {response}"
                    )));
                }
                Some(response) if response.starts_with("STATE ") => {
                    return Err(anyhow::anyhow!("обнаружена старая прошивка без версии"));
                }
                Some(response) => {
                    return Err(anyhow::anyhow!(format!(
                        "неожиданный ответ устройства: {response}"
                    )));
                }
                None => return Err(anyhow::anyhow!("таймаут проверки прошивки")),
            }
        }
    }

    fn wait_for_apply_ack(&mut self, timeout: Duration) -> anyhow::Result<()> {
        let deadline = Instant::now() + timeout;

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(anyhow::anyhow!("device did not acknowledge settings"));
            }

            match self.read_line(remaining)? {
                Some(response) if response == "OK" => return Ok(()),
                Some(response) if response == "ERR" => {
                    return Err(anyhow::anyhow!("device returned ERR"));
                }
                Some(response)
                    if response.is_empty()
                        || response.starts_with("READY")
                        || response.starts_with("INFO")
                        || response.starts_with("STATE")
                        || response.starts_with("PONG") => {}
                Some(response) => {
                    return Err(anyhow::anyhow!(format!(
                        "unexpected device response: {response}"
                    )));
                }
                None => return Err(anyhow::anyhow!("device read timed out")),
            }
        }
    }

    fn read_meaningful_line(&mut self, timeout: Duration) -> anyhow::Result<Option<String>> {
        let deadline = Instant::now() + timeout;

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Ok(None);
            }

            match self.read_line(remaining)? {
                Some(line) if line.is_empty() => continue,
                Some(line) => return Ok(Some(line)),
                None => return Ok(None),
            }
        }
    }

    fn drain_input(&mut self, budget: Duration) -> anyhow::Result<()> {
        let deadline = Instant::now() + budget;
        while Instant::now() < deadline {
            match self.read_line(Duration::from_millis(40))? {
                Some(_) => continue,
                None => break,
            }
        }
        Ok(())
    }

    fn resync(&mut self) {
        self.read_buffer.clear();
        let _ = self.port.clear(ClearBuffer::Input);
        let _ = self.drain_input(Duration::from_millis(80));
    }

    fn should_reopen(&self, error: &anyhow::Error) -> bool {
        let message = error.to_string().to_ascii_lowercase();
        message.contains("no such file")
            || message.contains("device not configured")
            || message.contains("broken pipe")
            || message.contains("input/output error")
            || message.contains("resource busy")
            || message.contains("disconnected")
    }
}

fn is_expected_firmware_line(line: &str) -> bool {
    let mut parts = line.split_whitespace();
    let prefix = parts.next();
    let firmware_id = parts.next();
    let version = parts.next();
    let expected_version = EXPECTED_FIRMWARE_VERSION.to_string();

    matches!(prefix, Some("INFO") | Some("READY"))
        && firmware_id == Some(EXPECTED_FIRMWARE_ID)
        && version == Some(expected_version.as_str())
}

impl DeviceConnection {
    fn read_line(&mut self, timeout: Duration) -> anyhow::Result<Option<String>> {
        let deadline = Instant::now() + timeout;

        loop {
            if let Some(newline) = self.read_buffer.iter().position(|byte| *byte == b'\n') {
                let line = self.read_buffer.drain(..=newline).collect::<Vec<u8>>();
                let text = String::from_utf8_lossy(&line);
                let trimmed = text.trim_matches(|ch| ch == '\r' || ch == '\n').trim();
                return Ok(Some(trimmed.to_string()));
            }

            if Instant::now() >= deadline {
                return Ok(None);
            }

            let mut chunk = [0_u8; 64];
            match self.port.read(&mut chunk) {
                Ok(0) => {}
                Ok(read) => self.read_buffer.extend_from_slice(&chunk[..read]),
                Err(error) if error.kind() == ErrorKind::TimedOut => {}
                Err(error) => return Err(anyhow::anyhow!(error.to_string())),
            }
        }
    }
}

fn timestamp_now() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::{probe_failure_kind, ProbeFailureKind};

    #[test]
    fn marks_explicit_wrong_firmware_as_incompatible() {
        assert_eq!(
            probe_failure_kind("обнаружена другая прошивка: INFO SOMETHING 1"),
            ProbeFailureKind::Incompatible
        );
        assert_eq!(
            probe_failure_kind("обнаружена старая прошивка без версии"),
            ProbeFailureKind::Incompatible
        );
    }

    #[test]
    fn treats_timeouts_and_noise_as_transient() {
        assert_eq!(
            probe_failure_kind("таймаут проверки прошивки"),
            ProbeFailureKind::Transient
        );
        assert_eq!(
            probe_failure_kind("неожиданный ответ устройства: READY"),
            ProbeFailureKind::Transient
        );
        assert_eq!(
            probe_failure_kind("device not configured"),
            ProbeFailureKind::Transient
        );
    }
}
