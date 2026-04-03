use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crossbeam_channel::Sender;
use ksni::blocking::TrayMethods;
use ksni::{menu::StandardItem, Icon, MenuItem, Tray};

use crate::state::{AppShared, DeviceCommand, RgbColor, SharedState};

pub fn spawn_tray_thread(
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
) -> thread::JoinHandle<()> {
    thread::Builder::new()
        .name("tray-worker".to_string())
        .spawn(move || {
            let tray = BacklightTray {
                shared: shared.clone(),
                device_tx: device_tx.clone(),
            };

            let handle = match tray.assume_sni_available(true).spawn() {
                Ok(handle) => handle,
                Err(_) => return,
            };

            loop {
                thread::sleep(Duration::from_secs(1));
                let _ = handle.update(|_| {});
            }
        })
        .expect("failed to spawn tray thread")
}

struct BacklightTray {
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
}

impl Tray for BacklightTray {
    fn icon_name(&self) -> String {
        "lumosbacklight".to_string()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let settings = self.shared.settings();
        build_tray_icons(settings.power, settings.color)
    }

    fn id(&self) -> String {
        "lumosbacklight".to_string()
    }

    fn title(&self) -> String {
        let settings = self.shared.settings();
        if settings.power {
            format!("Подсветка {}", settings.color.to_hex())
        } else {
            "Подсветка выключена".to_string()
        }
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let settings = self.shared.settings();
        let runtime = self.shared.runtime();
        ksni::ToolTip {
            icon_name: self.icon_name(),
            icon_pixmap: self.icon_pixmap(),
            title: "LumosBacklight".to_string(),
            description: format!(
                "Режим: {}\nЯркость: {}\nУстройство: {}",
                settings.mode.label(),
                settings.brightness,
                if runtime.device.connected {
                    "подключено"
                } else {
                    "не в сети"
                }
            ),
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let settings = self.shared.settings();
        let visible = self.shared.runtime().window_visible;

        vec![
            StandardItem {
                label: if visible {
                    "Скрыть окно".to_string()
                } else {
                    "Показать окно".to_string()
                },
                activate: Box::new(|tray: &mut Self| {
                    if tray.shared.runtime().window_visible {
                        tray.shared.hide_window();
                    } else {
                        tray.shared.show_window();
                    }
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: if settings.power {
                    "Выключить".to_string()
                } else {
                    "Включить".to_string()
                },
                activate: Box::new(|tray: &mut Self| {
                    tray.shared
                        .mutate(|state| state.settings.power = !state.settings.power);
                    let _ = tray.shared.persist();
                    tray.shared.request_device_apply(&tray.device_tx);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Выход".to_string(),
                activate: Box::new(|tray: &mut Self| {
                    tray.shared.request_quit_with_power_off(&tray.device_tx);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.shared.show_window();
    }
}

fn build_tray_icons(power: bool, color: RgbColor) -> Vec<Icon> {
    [22, 32, 64]
        .into_iter()
        .map(|size| build_tray_icon(size, power, color))
        .collect()
}

fn build_tray_icon(size: i32, power: bool, color: RgbColor) -> Icon {
    let size_usize = size as usize;
    let mut data = vec![0_u8; size_usize * size_usize * 4];
    let center = (size as f32 - 1.0) * 0.5;
    let outer = size as f32 * 0.44;
    let inner = size as f32 * 0.26;
    let glow = size as f32 * 0.50;

    let base = if power {
        color
    } else {
        RgbColor::new(132, 140, 156)
    };

    for y in 0..size_usize {
        for x in 0..size_usize {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            let mut pixel = [0_u8, 0_u8, 0_u8, 0_u8];

            if distance <= glow {
                let halo = smoothstep(glow, inner, distance);
                if halo > 0.0 {
                    let alpha = if power { 0.22 * halo } else { 0.10 * halo };
                    blend_pixel(
                        &mut pixel,
                        rgb_scale(base, if power { 0.85 } else { 0.55 }),
                        alpha,
                    );
                }
            }

            if distance <= outer && distance >= inner {
                let ring = smoothstep(outer, outer - size as f32 * 0.06, distance)
                    * smoothstep(inner, inner + size as f32 * 0.05, distance);
                if ring > 0.0 {
                    blend_pixel(&mut pixel, base, 0.95 * ring);
                }
            }

            if power && distance <= size as f32 * 0.10 {
                let core = smoothstep(size as f32 * 0.10, 0.0, distance);
                blend_pixel(&mut pixel, RgbColor::new(255, 255, 255), 0.92 * core);
            }

            if power {
                let hx = center + size as f32 * 0.18;
                let hy = center - size as f32 * 0.18;
                let hdx = x as f32 - hx;
                let hdy = y as f32 - hy;
                let highlight = (hdx * hdx + hdy * hdy).sqrt();
                let radius = size as f32 * 0.10;
                if highlight <= radius {
                    let shine = smoothstep(radius, 0.0, highlight);
                    blend_pixel(&mut pixel, RgbColor::new(255, 255, 255), 0.85 * shine);
                }
            }

            let offset = (y * size_usize + x) * 4;
            data[offset..offset + 4].copy_from_slice(&pixel);
        }
    }

    Icon {
        width: size,
        height: size,
        data,
    }
}

fn smoothstep(edge0: f32, edge1: f32, value: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() < f32::EPSILON {
        return 0.0;
    }
    let t = ((value - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn rgb_scale(color: RgbColor, factor: f32) -> RgbColor {
    RgbColor::new(
        (color.r as f32 * factor).round().clamp(0.0, 255.0) as u8,
        (color.g as f32 * factor).round().clamp(0.0, 255.0) as u8,
        (color.b as f32 * factor).round().clamp(0.0, 255.0) as u8,
    )
}

fn blend_pixel(pixel: &mut [u8; 4], color: RgbColor, alpha: f32) {
    let src_a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if src_a == 0 {
        return;
    }

    let dst_a = pixel[0] as f32 / 255.0;
    let src_a_f = src_a as f32 / 255.0;
    let out_a = src_a_f + dst_a * (1.0 - src_a_f);
    if out_a <= f32::EPSILON {
        return;
    }

    let dst_r = pixel[1] as f32 / 255.0;
    let dst_g = pixel[2] as f32 / 255.0;
    let dst_b = pixel[3] as f32 / 255.0;
    let src_r = color.r as f32 / 255.0;
    let src_g = color.g as f32 / 255.0;
    let src_b = color.b as f32 / 255.0;

    let out_r = (src_r * src_a_f + dst_r * dst_a * (1.0 - src_a_f)) / out_a;
    let out_g = (src_g * src_a_f + dst_g * dst_a * (1.0 - src_a_f)) / out_a;
    let out_b = (src_b * src_a_f + dst_b * dst_a * (1.0 - src_a_f)) / out_a;

    pixel[0] = (out_a * 255.0).round() as u8;
    pixel[1] = (out_r * 255.0).round().clamp(0.0, 255.0) as u8;
    pixel[2] = (out_g * 255.0).round().clamp(0.0, 255.0) as u8;
    pixel[3] = (out_b * 255.0).round().clamp(0.0, 255.0) as u8;
}
