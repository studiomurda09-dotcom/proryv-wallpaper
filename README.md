# Proryv Wallpaper

Живые обои для Windows, которые не тормозят компьютер. Картинки, GIF и видео со звуком — на рабочем столе под значками. Бесплатно, без рекламы и телеметрии, открытый код (GPL-3.0).

*English below.*

## Что умеет

- **Картинки, GIF и видео со звуком** как обои — под значками рабочего стола.
- **Настройки видео:** громкость и выключение звука, звук только когда рабочий стол на виду, заполнение (заполнить / вписать / растянуть / по центру), скорость 0.25–2×, повтор.
- **Плейлист:** несколько файлов, порядок перетаскиванием, смена по таймеру, вперемешку.
- **Плавная смена:** новые обои проявляются поверх старых — картинки, GIF и видео в любом сочетании. Отключается.
- **Свои настройки у каждых обоев:** заполнение и скорость видео.
- **Горячие клавиши** «пауза» и «следующие» (по умолчанию не заданы).
- **Обои с внешнего диска** возвращаются сами, когда диск подключится.
- **Обои день и ночь:** днём одни обои, ночью другие, время смены выбираете сами.
- **Отдельные обои на каждый монитор** или одни на все.
- **Пауза** во время игры и в окнах на весь экран (в том числе без рамок), от батареи и когда рабочий стол закрыт окнами. Если обоев не видно дольше 10 секунд (настраивается), видео выгружается вместе с декодером и потом продолжается с того же места.
- Значок в трее (настройки, пауза, следующие обои, выход), автозапуск с Windows.
- Ваши обычные обои Windows **не меняются**: живые обои рисуются поверх. Выключили программу — на месте ваша картинка.
- Обновление из программы с проверкой SHA-256, русский и английский интерфейс.

## Почему лёгкая

Обои рисует отдельный маленький процесс без браузера внутри:

- **Видео** — Media Foundation (Media Engine) с аппаратным декодированием DXVA прямо в текстуру Direct3D 11. Масштабирование тоже на видеокарте.
- **Картинка** — один готовый кадр в памяти (ширина × высота × 4 байта: около 8 МБ для Full HD, 32 МБ для 4K), из него окно перерисовывает себя. Процессор не занят.
- **Плавная смена** — окно новых обоев из прозрачного становится непрозрачным, смешивает их видеокарта (DWM). Старое видео на это время замирает: два видео сразу не декодируются. Память на время перехода (меньше секунды) нужна на оба файла. В игре, от батареи и под окнами обои меняются сразу.
- **GIF** — собираем кадры на маленьком холсте и растягиваем средствами GDI, не чаще 30 кадров в секунду.
- **Окно настроек** (Tauri + WebView2) — отдельный процесс. Закрыли окно — WebView выгружается целиком, обои остаются.

### Замеры

Windows 11 25H2, монитор 1920×1080, Intel Core i5-10400 (12 логических ядер), GeForce RTX 3060, релизная сборка 0.1.0. «Память» — личный рабочий набор процесса обоев (то, что показывает «Диспетчер задач»), CPU — от всего процессора, среднее за 20 секунд.

| Что на экране | Память | CPU |
| --- | --- | --- |
| Обои выключены (только значок в трее) | 1.5 МБ | 0% |
| Картинка 1920×1200 | 1.6 МБ (с 0.1.1 — около 10 МБ) | 0% |
| GIF 662×375, 50 кадров/с, растянут на экран | 10.9 МБ | 1.3% |
| Видео 1080p H.264 со звуком | 87 МБ | 0.7% (декодирует видеокарта) |
| То же видео, пока открыта игра (выгружено) | 6.4 МБ | 0% |

Окно настроек, пока открыто, добавляет обычные для WebView2 процессы; после закрытия они завершаются.

Для честности: видео больше 4K (например, 4500×3000) аппаратный декодер H.264 не тянет — Windows декодирует такое процессором, и память с нагрузкой вырастают в разы. Для обоев лучше брать видео до 3840×2160.

## Сборка

Нужны Rust (stable), Node.js 22 и WebView2 (есть в Windows 10/11).

```powershell
npm ci
.\build.ps1
```

Готовый установщик: `dist\ProryvWallpaper-Setup-<версия>.exe`. Он ставит программу для текущего пользователя (без прав администратора) в `%LOCALAPPDATA%\Programs\Proryv Wallpaper` и регистрирует её в «Установленных приложениях» как **Proryv Wallpaper**.

Релиз: тег `vX.Y.Z` → GitHub Actions собирает программу и установщик, при настроенном SignPath подписывает их и создаёт черновик релиза.

### Устройство

- `src-tauri/src/engine/` — движок обоев (`--engine`): окна под значками (`desktop.rs`), видео (`video.rs`), картинки и GIF (`picture.rs`), правила паузы (`policy.rs`), плавная смена (`fade.rs`), трей и плейлисты (`mod.rs`, `playlist.rs`).
- `src-tauri/src/lib.rs`, `shell.rs` — окно настроек: выбор файлов, миниатюры, автозапуск, связь с движком.
- `ui/` — интерфейс настроек (HTML/CSS/JS без сборщика).
- `installer/` — свой установщик в стиле линейки Proryv.

Настройки лежат в `%LOCALAPPDATA%\ProryvWallpaper\settings.json` (прошлая исправная копия — `settings.json.bak`), журнал ошибок движка — `engine.log` рядом.

---

# Proryv Wallpaper (English)

Live wallpaper for Windows that doesn't slow your PC down. Pictures, GIFs and video with sound on your desktop, under the icons. Free, no ads, no telemetry, open source (GPL-3.0).

## Features

- **Pictures, GIFs and video with sound** as wallpaper, under the desktop icons.
- **Video settings:** volume and mute, sound only while the desktop is visible, fill (fill / fit / stretch / center), speed 0.25–2×, loop.
- **Playlist:** several files, drag to reorder, change on a timer, shuffle.
- **Smooth change:** new wallpaper fades in over the old one — pictures, GIFs and video in any mix. Can be turned off.
- **Per-wallpaper settings:** fill and video speed.
- **Hotkeys** for pause and next (not set by default).
- **Wallpaper on an external drive** comes back by itself once the drive is connected.
- **Day and night:** one wallpaper by day, another by night, at the hours you choose.
- **Separate wallpaper per monitor** or one for all.
- **Pause** during games and full-screen windows (borderless too), on battery and when windows cover the desktop. If the wallpaper is hidden for more than 10 seconds (configurable), the video is unloaded together with its decoder and later resumes from the same spot.
- Tray icon (settings, pause, next wallpaper, exit), start with Windows.
- Your regular Windows wallpaper is **never changed**: live wallpaper is drawn on top. Close the app and your picture is back.
- In-app updates verified with SHA-256, Russian and English UI.

## Why it's light

The wallpaper is drawn by a separate small process with no browser inside:

- **Video** — Media Foundation (Media Engine) with DXVA hardware decoding straight into a Direct3D 11 texture; scaling happens on the GPU too.
- **Pictures** — one finished frame in memory (width × height × 4 bytes: about 8 MB for Full HD, 32 MB for 4K) that the window redraws itself from. No CPU use.
- **Smooth change** — the new wallpaper's window goes from transparent to opaque, blended by the GPU (DWM). The old video freezes meanwhile, so two videos are never decoded at once. Memory for both files is needed during the change (under a second). In a game, on battery and under windows the wallpaper changes at once.
- **GIF** — frames are composed on a small canvas and stretched with GDI, at most 30 frames per second.
- **Settings window** (Tauri + WebView2) is a separate process. Close it and the WebView is gone; the wallpaper keeps running.

### Measurements

Windows 11 25H2, 1920×1080 monitor, Intel Core i5-10400 (12 logical cores), GeForce RTX 3060, release build 0.1.0. "Memory" is the private working set of the wallpaper process (what Task Manager shows), CPU is of the whole processor, averaged over 20 seconds.

| On screen | Memory | CPU |
| --- | --- | --- |
| Wallpaper off (tray icon only) | 1.5 MB | 0% |
| 1920×1200 picture | 1.6 MB (about 10 MB since 0.1.1) | 0% |
| 662×375 GIF, 50 fps, stretched to the screen | 10.9 MB | 1.3% |
| 1080p H.264 video with sound | 87 MB | 0.7% (decoded by the GPU) |
| Same video while a game is open (unloaded) | 6.4 MB | 0% |

While open, the settings window adds the usual WebView2 processes; they exit when you close it.

To be fair: H.264 hardware decoders don't handle video larger than 4K (e.g. 4500×3000) — Windows decodes it on the CPU and memory and load grow many times. Keep wallpaper videos at 3840×2160 or below.

## Building

You need Rust (stable), Node.js 22 and WebView2 (built into Windows 10/11).

```powershell
npm ci
.\build.ps1
```

The installer lands in `dist\ProryvWallpaper-Setup-<version>.exe`. It installs per user (no admin rights) into `%LOCALAPPDATA%\Programs\Proryv Wallpaper` and registers as **Proryv Wallpaper** in Installed apps.

Release: push a `vX.Y.Z` tag → GitHub Actions builds the app and the installer, signs them when SignPath is configured and creates a draft release.

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
