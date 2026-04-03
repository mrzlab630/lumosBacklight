use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::Context as _;

pub const EXPECTED_FIRMWARE_ID: &str = "SCREEN_BACKLIGHT";
pub const EXPECTED_FIRMWARE_VERSION: u8 = 2;

const FQBN_NEW: &str = "arduino:avr:nano:cpu=atmega328";
const FQBN_OLD: &str = "arduino:avr:nano:cpu=atmega328old";

pub fn expected_firmware_line() -> String {
    format!("{EXPECTED_FIRMWARE_ID} {EXPECTED_FIRMWARE_VERSION}")
}

pub fn flash_firmware(port: &str) -> anyhow::Result<String> {
    let cli = find_arduino_cli().context("arduino-cli не найден")?;
    let sketch = find_firmware_sketch().context("директория прошивки не найдена")?;
    let cache_dir = firmware_cache_dir()?;

    let first = run_upload(&cli, &sketch, &cache_dir, port, FQBN_NEW)?;
    if first.status.success() {
        return Ok(format!("Прошивка записана через {FQBN_NEW} на {port}"));
    }

    let second = run_upload(&cli, &sketch, &cache_dir, port, FQBN_OLD)?;
    if second.status.success() {
        return Ok(format!("Прошивка записана через {FQBN_OLD} на {port}"));
    }

    Err(anyhow::anyhow!(format!(
        "Не удалось прошить Arduino.\n\n{}\n\n{}",
        output_summary(FQBN_NEW, &first),
        output_summary(FQBN_OLD, &second)
    )))
}

fn run_upload(
    cli: &Path,
    sketch: &Path,
    cache_dir: &Path,
    port: &str,
    fqbn: &str,
) -> anyhow::Result<Output> {
    fs::create_dir_all(cache_dir)
        .with_context(|| format!("failed to create {}", cache_dir.display()))?;

    Command::new(cli)
        .env("XDG_CACHE_HOME", cache_dir)
        .arg("compile")
        .arg("--upload")
        .arg("-p")
        .arg(port)
        .arg("--fqbn")
        .arg(fqbn)
        .arg(sketch)
        .output()
        .with_context(|| format!("failed to run {} for {}", cli.display(), fqbn))
}

fn output_summary(fqbn: &str, output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let body = if stderr.is_empty() {
        stdout
    } else if stdout.is_empty() {
        stderr
    } else {
        format!("{stdout}\n{stderr}")
    };
    format!(
        "{fqbn}: {}",
        if body.is_empty() {
            "<no output>"
        } else {
            &body
        }
    )
}

fn firmware_cache_dir() -> anyhow::Result<PathBuf> {
    let base = dirs::cache_dir().unwrap_or_else(env::temp_dir);
    let dir = base.join("lumosbacklight").join("arduino-cache");
    fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    Ok(dir)
}

fn find_firmware_sketch() -> anyhow::Result<PathBuf> {
    if let Some(path) = env::var_os("SCREEN_BACKLIGHT_FIRMWARE_DIR") {
        let custom = PathBuf::from(path);
        if custom.exists() {
            return Ok(custom);
        }
    }

    let bundled = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("firmware")
        .join("screen_backlight_controller");
    if bundled.exists() {
        return Ok(bundled);
    }

    Err(anyhow::anyhow!("firmware sketch directory was not found"))
}

fn find_arduino_cli() -> anyhow::Result<PathBuf> {
    if let Some(path) = env::var_os("SCREEN_BACKLIGHT_ARDUINO_CLI") {
        let custom = PathBuf::from(path);
        if custom.exists() {
            return Ok(custom);
        }
    }

    for candidate in cli_candidates() {
        if candidate.exists() {
            return Ok(candidate);
        }
    }

    Err(anyhow::anyhow!(
        "arduino-cli not found in SCREEN_BACKLIGHT_ARDUINO_CLI, PATH or common locations"
    ))
}

fn cli_candidates() -> Vec<PathBuf> {
    let mut candidates = vec![
        PathBuf::from("/usr/bin/arduino-cli"),
        PathBuf::from("/usr/local/bin/arduino-cli"),
    ];

    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            candidates.push(dir.join("arduino-cli"));
        }
    }

    candidates
}
