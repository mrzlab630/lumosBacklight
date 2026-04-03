# GitHub Release Checklist

## Перед публикацией

1. Проверить, что в репозитории нет `target/`, `dist/`, `.build/` и других локальных артефактов.
2. Проверить версию в [Cargo.toml](../Cargo.toml).
3. Обновить документацию, если менялись UI, протокол, упаковка или прошивка.
4. Проверить, что `README.md` соответствует текущему состоянию проекта.

## Локальная проверка

```bash
cargo fmt --all --check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release
bash ./scripts/build_deb.sh
```

## Проверка прошивки

```bash
python3 ./scripts/check_device.py <serial-port>
```

Ожидаемый критерий:
- устройство отвечает `INFO SCREEN_BACKLIGHT 2`
- тестовый `SET` подтверждается `OK`

## Подготовка релиза

1. Собрать пакет `.deb`
2. Подготовить changelog
3. Подготовить краткое описание релиза на GitHub
4. При необходимости приложить скриншоты UI

## Что приложить к GitHub Release

- `lumosbacklight_<version>_amd64.deb`
- краткое описание изменений
- список исправлений и новых возможностей

## После публикации

1. Проверить страницу релиза
2. Проверить скачивание `.deb`
3. Проверить установку на чистой Ubuntu-машине или VM
