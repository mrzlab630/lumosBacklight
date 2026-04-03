use std::cell::RefCell;
use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use crossbeam_channel::{Receiver, Sender};
use gtk::cairo;
use gtk::gdk;
use gtk::glib;

use crate::flash;
use crate::state::{
    AnimationMode, AppShared, DeviceCommand, PersistedSettings, RgbColor, SharedState, UiCommand,
    MAX_LEDS,
};

pub fn run_app(
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
    ui_rx: Receiver<UiCommand>,
) -> anyhow::Result<()> {
    let app = adw::Application::builder()
        .application_id("io.github.mrzlab630.lumosbacklight")
        .build();

    let shared_activate = shared.clone();
    let device_tx_activate = device_tx.clone();
    let ui_rx_activate = ui_rx.clone();

    app.connect_activate(move |app| {
        load_css();
        build_ui(
            app,
            shared_activate.clone(),
            device_tx_activate.clone(),
            ui_rx_activate.clone(),
        );
    });

    let _ = app.run();
    Ok(())
}

#[derive(Clone)]
struct Widgets {
    window: adw::ApplicationWindow,
    power_switch: gtk::Switch,
    flash_button: gtk::Button,
    brightness_scale: gtk::Scale,
    speed_scale: gtk::Scale,
    color_wheel: gtk::DrawingArea,
    color_state: Rc<RefCell<RgbColor>>,
    mode_static: gtk::ToggleButton,
    mode_fade: gtk::ToggleButton,
    mode_fire: gtk::ToggleButton,
    mode_chase: gtk::ToggleButton,
    led_scale: gtk::Scale,
    schedule_switch: gtk::Switch,
    on_hour: gtk::SpinButton,
    on_minute: gtk::SpinButton,
    off_hour: gtk::SpinButton,
    off_minute: gtk::SpinButton,
    schedule_status: gtk::Label,
}

fn build_ui(
    app: &adw::Application,
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
    ui_rx: Receiver<UiCommand>,
) {
    let initial = shared.settings();

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("LumosBacklight")
        .default_width(840)
        .default_height(560)
        .build();

    let header = adw::HeaderBar::new();
    header.add_css_class("flat");

    let title = adw::WindowTitle::builder().title("LumosBacklight").build();
    header.set_title_widget(Some(&title));

    let power_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(10)
        .build();
    let power_label = label_caption("Лента");
    let power_switch = gtk::Switch::builder()
        .active(initial.power)
        .valign(gtk::Align::Center)
        .build();
    let flash_button = gtk::Button::with_label("Прошить Arduino");
    flash_button.add_css_class("pill-button");
    power_box.append(&power_label);
    power_box.append(&power_switch);
    power_box.append(&flash_button);
    header.pack_end(&power_box);

    let root = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .build();
    root.append(&header);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .build();
    root.append(&scroller);

    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(14)
        .margin_bottom(14)
        .margin_start(14)
        .margin_end(14)
        .build();
    page.add_css_class("page-shell");
    scroller.set_child(Some(&page));

    let controls_row = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(10)
        .row_spacing(10)
        .max_children_per_line(4)
        .min_children_per_line(1)
        .build();
    controls_row.add_css_class("plain-flow");
    page.append(&controls_row);

    let brightness_card = slider_card("Яркость", initial.brightness as f64, 1.0, 255.0);
    let brightness_scale: gtk::Scale = brightness_card.1.clone();
    controls_row.insert(&brightness_card.0, -1);

    let speed_card = slider_card("Скорость", initial.speed as f64, 1.0, 255.0);
    let speed_scale: gtk::Scale = speed_card.1.clone();
    controls_row.insert(&speed_card.0, -1);

    let led_card = slider_card("Лента LED", initial.led_count as f64, 1.0, MAX_LEDS as f64);
    let led_scale: gtk::Scale = led_card.1.clone();
    controls_row.insert(&led_card.0, -1);

    let content = gtk::Grid::builder()
        .column_spacing(12)
        .row_spacing(12)
        .hexpand(true)
        .build();
    page.append(&content);

    let color_card = section_card("Цвет", "");
    let color_state = Rc::new(RefCell::new(initial.color));
    let color_wheel = build_color_wheel(color_state.clone());
    color_card.append(&color_wheel);
    color_card.set_hexpand(true);
    color_card.set_valign(gtk::Align::Start);
    content.attach(&color_card, 0, 0, 1, 1);

    let behavior_card = section_card("Поведение", "");
    behavior_card.add_css_class("behavior-card");
    behavior_card.set_hexpand(true);
    behavior_card.set_valign(gtk::Align::Start);

    let mode_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .build();
    mode_box.add_css_class("segment-row");
    let mode_static = gtk::ToggleButton::with_label("Статика");
    let mode_fade = gtk::ToggleButton::with_label("Пульс");
    let mode_fire = gtk::ToggleButton::with_label("Огонь");
    let mode_chase = gtk::ToggleButton::with_label("Бег");
    mode_fade.set_group(Some(&mode_static));
    mode_fire.set_group(Some(&mode_static));
    mode_chase.set_group(Some(&mode_static));
    mode_box.append(&mode_static);
    mode_box.append(&mode_fade);
    mode_box.append(&mode_fire);
    mode_box.append(&mode_chase);
    behavior_card.append(&mode_box);

    let divider = gtk::Separator::builder()
        .orientation(gtk::Orientation::Horizontal)
        .margin_top(4)
        .margin_bottom(4)
        .build();
    behavior_card.append(&divider);

    let schedule_head = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(10)
        .build();
    let schedule_label = label_caption("Расписание");
    let schedule_switch = gtk::Switch::builder()
        .active(initial.schedule.enabled)
        .halign(gtk::Align::Start)
        .build();
    schedule_head.append(&schedule_label);
    schedule_head.append(&schedule_switch);
    behavior_card.append(&schedule_head);

    let times = gtk::Grid::builder()
        .column_spacing(8)
        .row_spacing(8)
        .build();
    let on_hour = spin_button(initial.schedule.on_hour, 0.0, 23.0);
    let on_minute = spin_button(initial.schedule.on_minute, 0.0, 59.0);
    let off_hour = spin_button(initial.schedule.off_hour, 0.0, 23.0);
    let off_minute = spin_button(initial.schedule.off_minute, 0.0, 59.0);
    times.attach(&label_caption("Вкл"), 0, 0, 1, 1);
    times.attach(&on_hour, 1, 0, 1, 1);
    times.attach(&label_caption(":"), 2, 0, 1, 1);
    times.attach(&on_minute, 3, 0, 1, 1);
    times.attach(&label_caption("Выкл"), 0, 1, 1, 1);
    times.attach(&off_hour, 1, 1, 1, 1);
    times.attach(&label_caption(":"), 2, 1, 1, 1);
    times.attach(&off_minute, 3, 1, 1, 1);
    behavior_card.append(&times);

    let schedule_status = gtk::Label::new(None);
    schedule_status.add_css_class("dim-label");
    schedule_status.set_halign(gtk::Align::Start);
    behavior_card.append(&schedule_status);

    content.attach(&behavior_card, 1, 0, 1, 1);

    window.set_content(Some(&root));

    let widgets = Widgets {
        window: window.clone(),
        power_switch: power_switch.clone(),
        flash_button: flash_button.clone(),
        brightness_scale: brightness_scale.clone(),
        speed_scale: speed_scale.clone(),
        color_wheel: color_wheel.clone(),
        color_state: color_state.clone(),
        mode_static: mode_static.clone(),
        mode_fade: mode_fade.clone(),
        mode_fire: mode_fire.clone(),
        mode_chase: mode_chase.clone(),
        led_scale: led_scale.clone(),
        schedule_switch: schedule_switch.clone(),
        on_hour: on_hour.clone(),
        on_minute: on_minute.clone(),
        off_hour: off_hour.clone(),
        off_minute: off_minute.clone(),
        schedule_status: schedule_status.clone(),
    };

    let last_settings = Rc::new(RefCell::new(initial.clone()));
    sync_widgets(&widgets, &initial, &shared.runtime());

    connect_control_handlers(&widgets, app, shared.clone(), device_tx.clone());

    window.connect_close_request({
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        move |_| {
            shared.request_quit_with_power_off(&device_tx);
            glib::Propagation::Stop
        }
    });

    glib::timeout_add_local(Duration::from_millis(220), {
        let shared = shared.clone();
        let widgets = widgets.clone();
        let app = app.clone();
        move || {
            while let Ok(command) = ui_rx.try_recv() {
                match command {
                    UiCommand::ShowWindow => {
                        shared.mutate(|state| state.runtime.window_visible = true);
                        widgets.window.present();
                    }
                    UiCommand::HideWindow => {
                        shared.mutate(|state| state.runtime.window_visible = false);
                        widgets.window.hide();
                    }
                    UiCommand::Quit => {
                        app.quit();
                        return glib::ControlFlow::Break;
                    }
                }
            }

            let settings = shared.settings();
            let runtime = shared.runtime();

            if runtime.firmware.auto_prompt_pending && !runtime.firmware.flashing {
                shared.mutate(|state| {
                    state.runtime.firmware.auto_prompt_pending = false;
                    state.runtime.firmware.prompt_suppressed = true;
                });
                show_flash_offer_dialog(
                    &widgets.window,
                    shared.clone(),
                    device_tx.clone(),
                    runtime.firmware.target_port.clone(),
                    runtime.firmware.detected_message.clone(),
                );
            }

            if runtime.firmware.flash_result_pending {
                let result =
                    runtime.firmware.flash_result.clone().unwrap_or_else(|| {
                        "Операция прошивки завершилась без сообщения".to_string()
                    });
                shared.mutate(|state| state.runtime.firmware.flash_result_pending = false);
                show_info_dialog(&widgets.window, "Результат прошивки", &result);
            }

            if *last_settings.borrow() != settings {
                sync_widgets(&widgets, &settings, &runtime);
                *last_settings.borrow_mut() = settings;
            } else {
                sync_runtime_only(&widgets, &shared.settings(), &runtime);
            }

            glib::ControlFlow::Continue
        }
    });

    window.present();
}

fn connect_control_handlers(
    widgets: &Widgets,
    _app: &adw::Application,
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
) {
    widgets.power_switch.connect_state_set({
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        move |_, state| {
            persist_and_apply(&shared, &device_tx, |settings| {
                settings.power = state;
            });
            glib::Propagation::Proceed
        }
    });

    widgets.flash_button.connect_clicked({
        let window = widgets.window.clone();
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        move |_| {
            show_manual_flash_double_confirm(&window, shared.clone(), device_tx.clone());
        }
    });

    widgets.brightness_scale.connect_value_changed({
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        move |scale| {
            persist_and_apply(&shared, &device_tx, |settings| {
                settings.brightness = scale.value().round() as u8;
            });
        }
    });

    widgets.speed_scale.connect_value_changed({
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        move |scale| {
            persist_and_apply(&shared, &device_tx, |settings| {
                settings.speed = scale.value().round() as u8;
            });
        }
    });

    widgets.led_scale.connect_value_changed({
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        move |scale| {
            persist_and_apply(&shared, &device_tx, |settings| {
                settings.led_count = scale.value().round() as u16;
            });
        }
    });

    connect_color_wheel(
        &widgets.color_wheel,
        widgets.color_state.clone(),
        shared.clone(),
        device_tx.clone(),
    );

    /*
     * Color wheel is handled via custom DrawingArea gestures.
     */
    /*
     * Intentionally no system color dialog here.
     */
    let _ = {
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        (shared, device_tx)
    };

    connect_mode_toggle(
        &widgets.mode_static,
        AnimationMode::Static,
        shared.clone(),
        device_tx.clone(),
    );
    connect_mode_toggle(
        &widgets.mode_fade,
        AnimationMode::Fade,
        shared.clone(),
        device_tx.clone(),
    );
    connect_mode_toggle(
        &widgets.mode_fire,
        AnimationMode::Fire,
        shared.clone(),
        device_tx.clone(),
    );
    connect_mode_toggle(
        &widgets.mode_chase,
        AnimationMode::Chase,
        shared.clone(),
        device_tx.clone(),
    );

    widgets.schedule_switch.connect_active_notify({
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        let widgets = widgets.clone();
        move |_| {
            persist_and_apply(&shared, &device_tx, |settings| {
                settings.schedule.enabled = widgets.schedule_switch.is_active();
            });
        }
    });

    connect_spin(
        &widgets.on_hour,
        shared.clone(),
        device_tx.clone(),
        |settings, value| {
            settings.schedule.on_hour = value;
        },
    );
    connect_spin(
        &widgets.on_minute,
        shared.clone(),
        device_tx.clone(),
        |settings, value| {
            settings.schedule.on_minute = value;
        },
    );
    connect_spin(
        &widgets.off_hour,
        shared.clone(),
        device_tx.clone(),
        |settings, value| {
            settings.schedule.off_hour = value;
        },
    );
    connect_spin(
        &widgets.off_minute,
        shared.clone(),
        device_tx.clone(),
        |settings, value| {
            settings.schedule.off_minute = value;
        },
    );
}

fn connect_mode_toggle(
    button: &gtk::ToggleButton,
    mode: AnimationMode,
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
) {
    button.connect_toggled(move |button| {
        if button.is_active() {
            persist_and_apply(&shared, &device_tx, |settings| {
                settings.mode = mode;
            });
        }
    });
}

fn connect_spin<F>(
    spin: &gtk::SpinButton,
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
    updater: F,
) where
    F: Fn(&mut PersistedSettings, u8) + 'static,
{
    spin.connect_value_changed(move |spin| {
        let value = spin.value().round() as u8;
        persist_and_apply(&shared, &device_tx, |settings| updater(settings, value));
    });
}

fn sync_widgets(
    widgets: &Widgets,
    settings: &PersistedSettings,
    runtime: &crate::state::RuntimeState,
) {
    widgets.power_switch.set_active(settings.power);
    widgets
        .brightness_scale
        .set_value(settings.brightness as f64);
    widgets.speed_scale.set_value(settings.speed as f64);
    widgets.led_scale.set_value(settings.led_count as f64);
    *widgets.color_state.borrow_mut() = settings.color;
    widgets.color_wheel.queue_draw();
    widgets
        .schedule_switch
        .set_active(settings.schedule.enabled);
    widgets.on_hour.set_value(settings.schedule.on_hour as f64);
    widgets
        .on_minute
        .set_value(settings.schedule.on_minute as f64);
    widgets
        .off_hour
        .set_value(settings.schedule.off_hour as f64);
    widgets
        .off_minute
        .set_value(settings.schedule.off_minute as f64);
    widgets
        .mode_static
        .set_active(settings.mode == AnimationMode::Static);
    widgets
        .mode_fade
        .set_active(settings.mode == AnimationMode::Fade);
    widgets
        .mode_fire
        .set_active(settings.mode == AnimationMode::Fire);
    widgets
        .mode_chase
        .set_active(settings.mode == AnimationMode::Chase);
    sync_runtime_only(widgets, settings, runtime);
}

fn sync_runtime_only(
    widgets: &Widgets,
    settings: &PersistedSettings,
    runtime: &crate::state::RuntimeState,
) {
    widgets
        .schedule_status
        .set_label(if settings.schedule.enabled {
            if settings.schedule.active_now() {
                "Сейчас внутри окна активности"
            } else {
                "Сейчас вне окна активности"
            }
        } else {
            ""
        });

    widgets
        .flash_button
        .set_label(if runtime.firmware.flashing {
            "Прошивается..."
        } else if runtime.firmware.flash_recommended {
            "Прошить Arduino"
        } else {
            "Перепрошить"
        });
    widgets
        .flash_button
        .set_sensitive(!runtime.firmware.flashing);
    if runtime.firmware.flash_recommended {
        widgets.flash_button.add_css_class("suggested-action");
    } else {
        widgets.flash_button.remove_css_class("suggested-action");
    }
}

fn persist_and_apply<F>(shared: &Arc<SharedState>, device_tx: &Sender<DeviceCommand>, updater: F)
where
    F: FnOnce(&mut PersistedSettings),
{
    shared.mutate(|state| updater(&mut state.settings));
    let _ = shared.persist();
    shared.request_device_apply(device_tx);
}

fn show_manual_flash_double_confirm(
    window: &adw::ApplicationWindow,
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
) {
    let first = gtk::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .text("Ручная прошивка Arduino")
        .secondary_text(
            "Это перезапишет прошивку на подключённой Arduino и временно отключит подсветку.",
        )
        .build();
    first.add_button("Отмена", gtk::ResponseType::Cancel);
    first.add_button("Продолжить", gtk::ResponseType::Accept);
    first.connect_response({
        let window = window.clone();
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        move |dialog, response| {
            dialog.close();
            if response != gtk::ResponseType::Accept {
                return;
            }

            let second = gtk::MessageDialog::builder()
                .transient_for(&window)
                .modal(true)
                .text("Подтвердите прошивку")
                .secondary_text("Точно прошить Arduino сейчас? Во время прошивки управление лентой будет недоступно.")
                .build();
            second.add_button("Нет", gtk::ResponseType::Cancel);
            second.add_button("Да, прошить", gtk::ResponseType::Accept);
            second.connect_response({
                let shared = shared.clone();
                let device_tx = device_tx.clone();
                move |dialog, response| {
                    dialog.close();
                    if response == gtk::ResponseType::Accept {
                        begin_flash(shared.clone(), device_tx.clone());
                    }
                }
            });
            second.present();
        }
    });
    first.present();
}

fn show_flash_offer_dialog(
    window: &adw::ApplicationWindow,
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
    port: Option<String>,
    detected_message: Option<String>,
) {
    let body = detected_message.unwrap_or_else(|| {
        "Подключена Arduino без нужной прошивки. Хотите прошить её сейчас?".to_string()
    });
    let dialog = gtk::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .text("Нужна прошивка Arduino")
        .secondary_text(&body)
        .build();
    dialog.add_button("Позже", gtk::ResponseType::Cancel);
    dialog.add_button("Прошить", gtk::ResponseType::Accept);
    dialog.connect_response(move |dialog, response| {
        dialog.close();
        if response == gtk::ResponseType::Accept {
            if let Some(port) = port.clone() {
                begin_flash_to_port(shared.clone(), device_tx.clone(), port);
            } else {
                begin_flash(shared.clone(), device_tx.clone());
            }
        }
    });
    dialog.present();
}

fn show_info_dialog(window: &adw::ApplicationWindow, title: &str, body: &str) {
    let dialog = gtk::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .text(title)
        .secondary_text(body)
        .build();
    dialog.add_button("ОК", gtk::ResponseType::Close);
    dialog.connect_response(|dialog, _| dialog.close());
    dialog.present();
}

fn begin_flash(shared: Arc<SharedState>, device_tx: Sender<DeviceCommand>) {
    let settings = shared.settings();
    let runtime = shared.runtime();
    let port = runtime
        .firmware
        .target_port
        .or_else(|| (!settings.serial_port.trim().is_empty()).then_some(settings.serial_port));

    match port {
        Some(port) => begin_flash_to_port(shared, device_tx, port),
        None => {
            shared.mutate(|state| {
                state.runtime.firmware.flash_result =
                    Some("Не удалось определить serial-порт Arduino для прошивки.".to_string());
                state.runtime.firmware.flash_result_pending = true;
            });
        }
    }
}

fn begin_flash_to_port(shared: Arc<SharedState>, device_tx: Sender<DeviceCommand>, port: String) {
    if shared.runtime().firmware.flashing {
        return;
    }

    shared.mutate(|state| {
        state.runtime.firmware.flashing = true;
        state.runtime.firmware.flash_result = None;
        state.runtime.firmware.flash_result_pending = false;
        state.runtime.firmware.auto_prompt_pending = false;
        state.runtime.firmware.prompt_suppressed = false;
    });
    shared.request_device_apply(&device_tx);

    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(450));
        let result = flash::flash_firmware(&port);

        shared.mutate(|state| {
            state.runtime.firmware.flashing = false;
            state.runtime.firmware.flash_result_pending = true;
            match result {
                Ok(message) => {
                    state.runtime.firmware.flash_result = Some(message);
                    state.runtime.firmware.flash_recommended = false;
                    state.runtime.firmware.detected_message = None;
                    state.runtime.firmware.target_port = Some(port.clone());
                    state.runtime.device.last_error = None;
                }
                Err(error) => {
                    state.runtime.firmware.flash_result = Some(error.to_string());
                    state.runtime.firmware.flash_recommended = true;
                    state.runtime.firmware.target_port = Some(port.clone());
                }
            }
        });

        shared.request_device_apply(&device_tx);
    });
}

fn label_caption(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("dim-label");
    label.set_halign(gtk::Align::Start);
    label
}

fn tile_box(title: &str) -> gtk::Box {
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .css_classes(["glass-tile"])
        .build();
    let label = label_caption(title);
    card.append(&label);
    card
}

fn section_card(title: &str, subtitle: &str) -> gtk::Box {
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .css_classes(["glass-card"])
        .build();
    let title_label = gtk::Label::new(Some(title));
    title_label.add_css_class("card-title");
    title_label.set_halign(gtk::Align::Start);
    card.append(&title_label);
    if !subtitle.is_empty() {
        let subtitle_label = gtk::Label::new(Some(subtitle));
        subtitle_label.add_css_class("dim-label");
        subtitle_label.set_wrap(true);
        subtitle_label.set_halign(gtk::Align::Start);
        card.append(&subtitle_label);
    }
    card
}

fn slider_card(title: &str, value: f64, min: f64, max: f64) -> (gtk::Box, gtk::Scale) {
    let card = tile_box(title);
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, min, max, 1.0);
    scale.set_value(value);
    scale.set_draw_value(true);
    scale.set_hexpand(true);
    card.append(&scale);
    (card, scale)
}

fn spin_button(value: u8, min: f64, max: f64) -> gtk::SpinButton {
    gtk::SpinButton::with_range(min, max, 1.0).tap(|spin| spin.set_value(value as f64))
}

trait Tap: Sized {
    fn tap<F>(self, f: F) -> Self
    where
        F: FnOnce(&Self);
}

impl<T> Tap for T {
    fn tap<F>(self, f: F) -> Self
    where
        F: FnOnce(&Self),
    {
        f(&self);
        self
    }
}

fn build_color_wheel(color_state: Rc<RefCell<RgbColor>>) -> gtk::DrawingArea {
    let wheel = gtk::DrawingArea::builder()
        .content_width(220)
        .content_height(220)
        .hexpand(false)
        .halign(gtk::Align::Center)
        .css_classes(["color-wheel"])
        .build();

    wheel.set_draw_func(move |_area, cr, width, height| {
        draw_color_wheel(cr, width as f64, height as f64, *color_state.borrow());
    });

    wheel
}

fn connect_color_wheel(
    wheel: &gtk::DrawingArea,
    color_state: Rc<RefCell<RgbColor>>,
    shared: Arc<SharedState>,
    device_tx: Sender<DeviceCommand>,
) {
    let click = gtk::GestureClick::new();
    {
        let wheel = wheel.clone();
        let color_state = color_state.clone();
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        click.connect_pressed(move |_gesture, _n_press, x, y| {
            update_color_from_point(&wheel, x, y, &color_state, &shared, &device_tx);
        });
    }
    wheel.add_controller(click);

    let drag = gtk::GestureDrag::new();
    let drag_origin = Rc::new(RefCell::new((0.0_f64, 0.0_f64)));
    {
        let drag_origin = drag_origin.clone();
        drag.connect_drag_begin(move |_gesture, start_x, start_y| {
            *drag_origin.borrow_mut() = (start_x, start_y);
        });
    }
    {
        let wheel = wheel.clone();
        let color_state = color_state.clone();
        let shared = shared.clone();
        let device_tx = device_tx.clone();
        drag.connect_drag_update(move |_gesture, offset_x, offset_y| {
            let (start_x, start_y) = *drag_origin.borrow();
            update_color_from_point(
                &wheel,
                start_x + offset_x,
                start_y + offset_y,
                &color_state,
                &shared,
                &device_tx,
            );
        });
    }
    wheel.add_controller(drag);
}

fn update_color_from_point(
    wheel: &gtk::DrawingArea,
    x: f64,
    y: f64,
    color_state: &Rc<RefCell<RgbColor>>,
    shared: &Arc<SharedState>,
    device_tx: &Sender<DeviceCommand>,
) {
    let width = wheel.width() as f64;
    let height = wheel.height() as f64;
    let center_x = width * 0.5;
    let center_y = height * 0.5;
    let radius = width.min(height) * 0.5 - 10.0;
    let dx = x - center_x;
    let dy = y - center_y;
    let distance = (dx * dx + dy * dy).sqrt();
    if distance > radius {
        return;
    }

    let hue = ((dy.atan2(dx) / (2.0 * PI)) + 1.0).rem_euclid(1.0);
    let saturation = (distance / radius).clamp(0.0, 1.0);
    let next = hsv_to_rgb(hue as f32, saturation as f32, 1.0);
    if *color_state.borrow() == next {
        return;
    }

    *color_state.borrow_mut() = next;
    wheel.queue_draw();
    persist_and_apply(shared, device_tx, |settings| {
        settings.color = next;
    });
}

fn draw_color_wheel(cr: &cairo::Context, width: f64, height: f64, color: RgbColor) {
    let center_x = width * 0.5;
    let center_y = height * 0.5;
    let radius = width.min(height) * 0.5 - 10.0;

    cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
    cr.arc(center_x, center_y, radius + 6.0, 0.0, PI * 2.0);
    let _ = cr.fill();

    let step = 4.0_f64;
    let mut py = 0.0_f64;
    while py <= height {
        let mut px = 0.0_f64;
        while px <= width {
            let dx = px - center_x;
            let dy = py - center_y;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance <= radius {
                let hue = ((dy.atan2(dx) / (2.0 * PI)) + 1.0).rem_euclid(1.0);
                let saturation = (distance / radius).clamp(0.0, 1.0);
                let rgb = hsv_to_rgb(hue as f32, saturation as f32, 1.0);
                cr.set_source_rgb(
                    rgb.r as f64 / 255.0,
                    rgb.g as f64 / 255.0,
                    rgb.b as f64 / 255.0,
                );
                cr.arc(px, py, step * 0.52, 0.0, PI * 2.0);
                let _ = cr.fill();
            }
            px += step;
        }
        py += step;
    }

    cr.set_source_rgba(1.0, 1.0, 1.0, 0.24);
    cr.arc(center_x, center_y, radius, 0.0, PI * 2.0);
    cr.set_line_width(1.5);
    let _ = cr.stroke();

    let (hue, saturation) = rgb_to_hs(color);
    let angle = hue as f64 * PI * 2.0;
    let marker_radius = saturation as f64 * radius;
    let marker_x = center_x + angle.cos() * marker_radius;
    let marker_y = center_y + angle.sin() * marker_radius;

    cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
    cr.arc(marker_x, marker_y, 9.0, 0.0, PI * 2.0);
    let _ = cr.fill();
    cr.set_source_rgba(0.05, 0.07, 0.10, 0.66);
    cr.arc(marker_x, marker_y, 11.0, 0.0, PI * 2.0);
    cr.set_line_width(2.0);
    let _ = cr.stroke();
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> RgbColor {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor();
    let f = h - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));

    let (r, g, b) = match i as i32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };

    RgbColor::new((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

fn rgb_to_hs(color: RgbColor) -> (f32, f32) {
    let r = color.r as f32 / 255.0;
    let g = color.g as f32 / 255.0;
    let b = color.b as f32 / 255.0;
    let max = r.max(g.max(b));
    let min = r.min(g.min(b));
    let delta = max - min;

    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0) / 6.0
    } else if max == g {
        (((b - r) / delta) + 2.0) / 6.0
    } else {
        (((r - g) / delta) + 4.0) / 6.0
    };

    let saturation = if max == 0.0 { 0.0 } else { delta / max };
    (hue, saturation)
}

fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        "
        window {
            background:
                radial-gradient(circle at top left, rgba(255,120,84,0.22), transparent 30%),
                radial-gradient(circle at top right, rgba(77,192,255,0.18), transparent 26%),
                linear-gradient(to bottom, rgba(18,22,30,0.96), rgba(10,14,20,0.98));
        }

        .page-shell {
            padding-bottom: 12px;
        }

        .glass-card, .glass-tile {
            background: transparent;
            border: none;
            box-shadow: none;
            padding: 0;
        }

        .plain-flow > flowboxchild {
            padding: 0;
        }

        .glass-card > box,
        .glass-tile > box {
            background: transparent;
        }

        .behavior-card {
            min-width: 280px;
        }

        .glass-segment {
            background: alpha(@window_bg_color, 0.42);
            border: 1px solid alpha(white, 0.10);
            border-radius: 18px;
            padding: 4px;
        }

        .glass-segment > button.toggle {
            border-radius: 14px;
            padding: 8px 14px;
        }

        .card-title {
            font-size: 1.18rem;
            font-weight: 700;
            margin-bottom: 2px;
        }

        .dim-label {
            opacity: 0.78;
        }

        .pill-button {
            border-radius: 16px;
            padding: 8px 14px;
        }

        .error-label {
            color: #ff8a7b;
        }
        ",
    );

    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("display unavailable"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}
