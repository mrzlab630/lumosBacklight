# Сборка и установка

## Зависимости Ubuntu

```bash
sudo apt update
sudo apt install -y \
  build-essential \
  pkg-config \
  libglib2.0-dev \
  libgdk-pixbuf-2.0-dev \
  libgtk-4-dev \
  libadwaita-1-dev
```

Дополнительно для прошивки Arduino:

```bash
sudo apt install -y arduino-cli
```

## Сборка desktop-приложения

Debug-сборка:

```bash
cargo build
```

Release-сборка:

```bash
cargo build --release
```

## Локальный запуск

```bash
./target/debug/lumosbacklight
```

## Сборка пакета для Ubuntu

```bash
./scripts/build_deb.sh
```

Результат:

```text
dist/lumosbacklight_<version>_amd64.deb
```

## Установка пакета

```bash
sudo apt install ./dist/lumosbacklight_<version>_amd64.deb
```

## Проверка качества

```bash
cargo fmt --check
cargo test
cargo clippy --all-targets --all-features -- -D warnings
```
