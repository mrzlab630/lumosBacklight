#![forbid(unsafe_code)]

mod app;
mod device;
mod flash;
mod scheduler;
mod state;
mod tray;

use std::sync::Arc;

use anyhow::Context;
use app::run_app;
use crossbeam_channel::unbounded;
use device::spawn_device_thread;
use scheduler::spawn_scheduler_thread;
use state::{AppShared, DeviceCommand, SharedState, UiCommand};
use tray::spawn_tray_thread;

fn main() -> anyhow::Result<()> {
    let shared = Arc::new(SharedState::load().context("failed to load desktop app state")?);
    let (device_tx, device_rx) = unbounded::<DeviceCommand>();
    let (ui_tx, ui_rx) = unbounded::<UiCommand>();

    let _device_handle = spawn_device_thread(shared.clone(), device_rx);
    let _scheduler_handle = spawn_scheduler_thread(shared.clone(), device_tx.clone());
    let _tray_handle = spawn_tray_thread(shared.clone(), device_tx.clone());
    shared.set_ui_sender(ui_tx);
    shared.request_device_apply(&device_tx);
    run_app(shared, device_tx, ui_rx)
}
