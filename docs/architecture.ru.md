# Архитектура проекта

## Назначение

Проект управляет адресной подсветкой на базе `Arduino Nano` и `WS2812/NeoPixel`-ленты. Desktop-приложение хранит настройки, работает с расписанием, взаимодействует с tray и общается с платой по serial.

## Основные модули desktop-приложения

- [src/main.rs](../src/main.rs) — точка входа, запуск worker-потоков и GTK-приложения
- [src/app.rs](../src/app.rs) — построение UI, обработка пользовательских действий, окна и диалоги
- [src/device.rs](../src/device.rs) — автопоиск serial-порта, проверка совместимости прошивки, отправка команд на Arduino
- [src/scheduler.rs](../src/scheduler.rs) — логика включения и выключения по времени
- [src/state.rs](../src/state.rs) — общие настройки, runtime-состояние, сериализация настроек
- [src/flash.rs](../src/flash.rs) — локальная прошивка Arduino через `arduino-cli`
- [src/tray.rs](../src/tray.rs) — tray-иконка и меню статуса

## Поток выполнения

1. Приложение загружает настройки из `~/.config/lumosbacklight/settings.json`.
Если нового файла ещё нет, приложение читает старые настройки из `~/.config/screen-backlight-desktop/settings.json`.
2. Запускаются отдельные worker-потоки:
   - `device-worker`
   - `schedule-worker`
   - `tray-worker`
3. UI отправляет обновления настроек в `device-worker`.
4. `device-worker` ищет совместимую Arduino, проверяет сигнатуру прошивки и применяет состояние ленты.
5. `schedule-worker` сравнивает текущее время с расписанием и меняет `power`.
6. При ручной прошивке `flash.rs` запускает `arduino-cli compile --upload`.

## Протокол между UI и прошивкой

Desktop-приложение использует текстовый serial-протокол.

Команды:
- `INFO`
- `GET`
- `SET <power> <brightness> <r> <g> <b> <mode> <speed> <led_count>`

Ожидаемая сигнатура прошивки:
- `INFO SCREEN_BACKLIGHT 2`

## Требования к железу

- `Arduino Nano`
- адресная лента `WS2812/NeoPixel`
- data pin: `D13`
- общая земля между платой и лентой

## Ограничения

- проект рассчитан на `Arduino Nano`, поэтому лимит ленты ограничен `300 LED`
- для длинных лент и сложных эффектов лучше переходить на `ESP32`
