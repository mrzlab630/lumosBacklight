# Релизный процесс

## Что должно быть чистым перед релизом

1. `cargo fmt --check`
2. `cargo test`
3. `cargo clippy --all-targets --all-features -- -D warnings`
4. успешная release-сборка
5. успешная сборка `.deb`

## Версионирование

Версия задаётся в:

- [Cargo.toml](../Cargo.toml)
- [Cargo.lock](../Cargo.lock)

Перед релизом:

1. поднять версию в `Cargo.toml`
2. пересобрать проект
3. собрать пакет

## Сборка релиза

```bash
cargo build --release
./scripts/build_deb.sh
```

## Что публиковать на GitHub

В репозиторий:
- исходники `src/`
- прошивку `firmware/`
- packaging-файлы
- скрипты
- документацию

Не публиковать в git:
- `target/`
- `dist/`
- `.build/`
- локальные кеши и build-output

## Рекомендуемые GitHub assets

- исходный код репозитория
- `.deb`-пакет из `dist/`
- краткое описание изменений релиза

## Автоматическая проверка на GitHub

Для pull request и push используется workflow:

- [.github/workflows/ci.yml](../.github/workflows/ci.yml)

Он проверяет:
- `cargo fmt --all --check`
- `cargo test`
- `cargo clippy --all-targets --all-features -- -D warnings`
- `cargo build --release`
- сборку `.deb`-пакета
