# ZapretOne

Единое Windows-приложение, которое объединяет **[zapret-discord-youtube](https://github.com/flowseal/zapret-discord-youtube)** и **Cloudflare One Client (WARP)**.

## Возможности

- **Правильный порядок запуска:** всегда сначала поднимает `zapret` (`winws2.exe` / `winws.exe` + `WinDivert`), ждёт инициализации и только после этого подключает Cloudflare One Client (`warp-cli`).
- **Корректное отключение:** сначала отключает Cloudflare, затем завершает `zapret`, чтобы сетевое соединение не «зависало».
- **Автоподбор стратегии:** тестирует доступные `.bat`-стратегии `zapret` в связке с Cloudflare One (быстрый подбор до первой рабочей или полный тест всех с замером задержки).
- **Мастер первичной настройки:** при первом запуске проверяет наличие `zapret` и Cloudflare One Client и умеет автоматически скачать/установить оба компонента и зарегистрировать бесплатный WARP.
- **Автообновление `zapret`:** отслеживает свежие релизы `flowseal/zapret-discord-youtube` через GitHub API, сохраняет пользовательские списки (`*-user.txt`) и делает резервную копию с откатом в один клик.
- **Системный трей и права администратора:** автоматически запрашивает UAC при запуске (для `WinDivert`) и сворачивается в трей Windows.

## Сборка установщика `.exe` / `.msi` для Windows

### Вариант 1: Через GitHub Actions (проще всего)
При каждом пуше в `main` (или вручную во вкладке **Actions → Build Windows Installer**) собирается готовый `.exe` (NSIS) и `.msi` установщик, которым можно сразу делиться с друзьями.

### Вариант 2: Локально на Windows
Требуется Node.js 22+, Rust (MSVC toolchain) и WebView2 (встроен в Windows 10/11):

```bash
npm install
npm run tauri build
```

Готовые установщики появятся в:
- `src-tauri/target/release/bundle/nsis/ZapretOne_<version>_x64-setup.exe`
- `src-tauri/target/release/bundle/msi/ZapretOne_<version>_x64_en-US.msi`

## Антивирусы и безопасность

ZapretOne использует официальный драйвер `WinDivert` (из состава `zapret`) для обработки сетевых пакетов на уровне ОС. Из-за этого некоторые антивирусы (Kaspersky, Windows Defender, Dr.Web) могут выдавать ложные срабатывания (`RiskTool` / `PUA`).

Рекомендуется добавить в исключения антивируса две папки:
- `C:\Program Files\ZapretOne`
- `%LOCALAPPDATA%\ZapretOne`

Все официальные релизы собираются автоматически из открытого исходного кода через GitHub Actions.

## Лицензия

Проект распространяется под лицензией [MIT](LICENSE).
