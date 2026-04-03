# Прошивка Arduino

## Расположение прошивки

Файл прошивки:

[screen_backlight_controller.ino](../firmware/screen_backlight_controller/screen_backlight_controller.ino)

## Автоматическая прошивка из UI

Если desktop-приложение находит Arduino без совместимой прошивки, оно предлагает прошить плату автоматически.

Также в UI есть кнопка ручной прошивки с двойным подтверждением.

## Ручная прошивка через arduino-cli

Новый bootloader:

```bash
arduino-cli compile --upload \
  --fqbn arduino:avr:nano:cpu=atmega328 \
  -p <serial-port> \
  firmware/screen_backlight_controller
```

Старый bootloader:

```bash
arduino-cli compile --upload \
  --fqbn arduino:avr:nano:cpu=atmega328old \
  -p <serial-port> \
  firmware/screen_backlight_controller
```

## Проверка прошивки

```bash
python3 ./scripts/check_device.py <serial-port>
```

Скрипт проверяет:
- ответ на `INFO`
- чтение состояния
- применение тестового `SET`
- команду выключения

## Ожидаемая сигнатура

```text
INFO SCREEN_BACKLIGHT 2
```
