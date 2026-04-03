# LumosBacklight

Нативное приложение для Ubuntu, которое управляет адресной LED-лентой через `Arduino Nano`.

Проект состоит из двух частей:
- desktop-приложение на `Rust + GTK4 + libadwaita`;
- прошивка для `Arduino Nano`, управляющая `WS2812/NeoPixel`-лентой по serial.

Поддерживается:
- включение и выключение ленты;
- выбор цвета через круглую палитру;
- яркость;
- режимы `Статика`, `Пульс`, `Огонь`, `Бег`;
- скорость анимации;
- включение и выключение по расписанию;
- проверка и прошивка Arduino из UI;
- tray-интеграция для Ubuntu.

## Структура проекта

- [src](./src) — код desktop-приложения и UI
- [firmware/screen_backlight_controller](./firmware/screen_backlight_controller) — прошивка для `Arduino Nano`
- [packaging](./packaging) — `.desktop`-файл и иконка приложения
- [scripts](./scripts) — сборка пакета и проверочные утилиты
- [docs](./docs) — полная документация на русском

## Быстрый старт

1. Установи зависимости Ubuntu:

```bash
sudo apt install -y pkg-config libglib2.0-dev libgdk-pixbuf-2.0-dev libgtk-4-dev libadwaita-1-dev
```

2. Собери приложение:

```bash
cargo build
```

3. Запусти приложение:

```bash
./target/debug/lumosbacklight
```

## Проверка качества

```bash
cargo fmt
cargo test
cargo clippy --all-targets --all-features -- -D warnings
```

## Сборка DEB-пакета

```bash
./scripts/build_deb.sh
```

Готовый пакет появляется в `dist/`.

## Документация

- [Архитектура](./docs/architecture.ru.md)
- [Сборка и установка](./docs/build-and-install.ru.md)
- [Прошивка Arduino](./docs/firmware.ru.md)
- [Релизный процесс](./docs/release.ru.md)
- [GitHub Release Checklist](./docs/github-release-checklist.ru.md)

## GitHub

- CI-конвейер: [.github/workflows/ci.yml](./.github/workflows/ci.yml)
- лицензия: [LICENSE](./LICENSE)
