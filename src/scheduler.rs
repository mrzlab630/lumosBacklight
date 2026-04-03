use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crossbeam_channel::Sender;

use crate::state::{AppShared, DeviceCommand, SharedState};

pub fn spawn_scheduler_thread(
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name("schedule-worker".to_string())
        .spawn(move || loop {
            let (enabled, active_now, current_power) = {
                let settings = shared.settings();
                (
                    settings.schedule.enabled,
                    settings.schedule.active_now(),
                    settings.power,
                )
            };

            if enabled && active_now != current_power {
                shared.mutate(|state| state.settings.power = active_now);
                let _ = shared.persist();
                shared.request_device_apply(&device_tx);
            }

            thread::sleep(Duration::from_secs(15));
        })
        .expect("failed to spawn scheduler thread")
}
