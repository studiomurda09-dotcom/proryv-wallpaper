"use strict";
/* Английский перевод. Интерфейс пишется по-русски, наблюдатель переводит текст, который
   появляется на странице. Строки с числами и именами — через L(ru, en) в коде.
   Внутрь [data-raw] не лезем: там имена файлов пользователя. */

const EN = {
  "Свернуть": "Minimize",
  "Закрыть": "Close",
  "Обои": "Wallpaper",
  "Видео и звук": "Video & sound",
  "Экономия": "Saving",
  "Настройки": "Settings",
  "О программе": "About",
  "Отмена": "Cancel",
  "Да": "Yes",
  "Нет": "No",
  "Обновить": "Update",
  "Позже": "Later",
  "ОБОИ ВЫКЛЮЧЕНЫ": "WALLPAPER IS OFF",
  "МБ": "MB",
  "Добавить обои": "Add wallpaper",
  "Пауза": "Pause",
  "Следующие": "Next",
  "Добавьте картинку, GIF или видео — они встанут на рабочий стол под значки.": "Add a picture, GIF or video — it goes on the desktop under the icons.",
  "Мониторы": "Monitors",
  "Одни обои на всех мониторах": "Same wallpaper on all monitors",
  "Выключите, чтобы на каждом мониторе были свои.": "Turn off to give every monitor its own.",
  "Ваши обои": "Your wallpapers",
  "Убрать": "Remove",
  "Свои настройки": "Own settings",
  "Настройки этих обоев": "Settings for this wallpaper",
  "Готово": "Done",
  "Порядок меняется перетаскиванием карточек. Можно перетащить файлы прямо в окно. Картинки: JPG, PNG, WebP, BMP. Анимации: GIF. Видео: MP4, WebM, MKV, MOV, AVI, WMV.": "Drag the cards to change their order. You can drop files right into this window. Pictures: JPG, PNG, WebP, BMP. Animations: GIF. Video: MP4, WebM, MKV, MOV, AVI, WMV.",
  "Отпустите, чтобы добавить обои": "Drop to add wallpaper",
  "Во время игры обои стоят на паузе и не занимают память.": "While you play, the wallpaper is paused and takes no memory.",
  "Окно настроек можно закрыть — обои продолжат работать из трея.": "You can close this window — the wallpaper keeps running from the tray.",
  "Видео декодирует видеокарта, процессор почти не нагружается.": "Video is decoded by the graphics card, the CPU barely notices.",
  "Картинка в обоях не занимает процессор, а памяти ей нужно около 8 МБ на экран Full HD.": "A picture wallpaper uses no CPU and needs about 8 MB of memory on a Full HD screen.",
  "Бесплатно навсегда: без рекламы, телеметрии и платных версий. Открытый код.": "Free forever: no ads, no telemetry, no paid versions. Open source.",
  "Видео декодирует видеокарта, а не процессор. Всё применяется сразу — кнопки «Сохранить» нет.": "Video is decoded by the graphics card, not the CPU. Everything applies instantly — there is no Save button.",
  "Изображение": "Picture",
  "Заполнение": "Fill",
  "Как вписать картинку или видео в экран. Для отдельных обоев можно задать своё — кнопкой на карточке.": "How the picture or video fits the screen. A single wallpaper can have its own — use the button on its card.",
  "Заполнить (обрезать края)": "Fill (crop edges)",
  "Вписать целиком": "Fit whole",
  "Растянуть": "Stretch",
  "По центру, без масштаба": "Center, no scaling",
  "Скорость видео": "Video speed",
  "1× — обычная": "1× — normal",
  "Повторять видео": "Loop video",
  "Если выключить, после конца видео включатся следующие обои из списка.": "If off, the next wallpaper from the list starts when the video ends.",
  "Звук": "Sound",
  "Без звука": "Mute",
  "Звук видео выключен полностью.": "Video sound is fully off.",
  "Громкость": "Volume",
  "Звук только на рабочем столе": "Sound only on the desktop",
  "Когда рабочий стол закрыт окнами, обои замолкают. Звук идёт от одного видео — с главного монитора.": "When windows cover the desktop, the wallpaper goes quiet. Sound comes from one video — on the main monitor.",
  "Плейлист": "Playlist",
  "Менять обои": "Change wallpaper",
  "Если в списке несколько файлов.": "When the list has several files.",
  "Не менять": "Don't change",
  "Каждую минуту": "Every minute",
  "Каждые 5 минут": "Every 5 minutes",
  "Каждые 15 минут": "Every 15 minutes",
  "Каждые 30 минут": "Every 30 minutes",
  "Каждый час": "Every hour",
  "Каждые 3 часа": "Every 3 hours",
  "Плавная смена": "Smooth change",
  "Новые обои проявляются поверх старых. На паузе в игре, от батареи и когда стол закрыт, обои меняются сразу.": "New wallpaper fades in over the old one. While paused in a game, on battery or with the desktop covered, it changes at once.",
  "Вперемешку": "Shuffle",
  "Следующие обои выбираются случайно.": "The next wallpaper is picked at random.",
  "Обои день и ночь": "Day and night wallpaper",
  "Днём одни обои, ночью другие. Ночные добавляются на вкладке «Обои».": "One wallpaper by day, another by night. Add the night ones on the Wallpaper tab.",
  "День начинается": "Day starts at",
  "Ночь начинается": "Night starts at",
  "День": "Day",
  "Ночь": "Night",
  "ПРОЦЕССОР": "CPU",
  "Ставить на паузу": "Pause",
  "Во время игры и в полноэкранных окнах": "During games and full-screen windows",
  "Видеокарта и процессор целиком достаются игре. Работает и для окон без рамок на весь экран.": "The GPU and CPU go entirely to the game. Works for borderless full-screen windows too.",
  "От батареи": "On battery",
  "Ноутбук без зарядки или включена экономия заряда — на экране остаётся неподвижный кадр.": "Laptop unplugged or battery saver on — a still frame stays on screen.",
  "Когда рабочий стол закрыт окнами": "When windows cover the desktop",
  "Если обои на мониторе не видно, крутить их незачем.": "If the wallpaper can't be seen, there's no point playing it.",
  "Выгружать из памяти": "Unload from memory",
  "Если обои на паузе и их не видно, видео закрывается вместе с декодером и освобождает почти всю память. Потом продолжится с того же места.": "When the wallpaper is paused and hidden, the video closes together with its decoder and frees almost all memory. It resumes from the same spot later.",
  "Через 5 секунд": "After 5 seconds",
  "Через 10 секунд": "After 10 seconds",
  "Через 30 секунд": "After 30 seconds",
  "Через минуту": "After a minute",
  "Через 5 минут": "After 5 minutes",
  "Как это устроено": "How it works",
  "Без браузера внутри": "No browser inside",
  "Обои рисует маленький нативный процесс: Media Foundation и видеокарта для видео, сама Windows — для картинок. Это окно настроек можно закрыть — обои останутся, а память от окна освободится.": "The wallpaper is drawn by a small native process: Media Foundation and the GPU for video, Windows itself for pictures. You can close this settings window — the wallpaper stays and the window's memory is freed.",
  "Картинка — один готовый кадр": "A picture is one finished frame",
  "Он лежит в памяти, чтобы рабочий стол мог перерисоваться: около 8 МБ для экрана Full HD и 32 МБ для 4K. Процессор при этом не занят.": "It stays in memory so the desktop can redraw itself: about 8 MB for a Full HD screen and 32 MB for 4K. The CPU stays idle.",
  "Всё сохраняется само — кнопки «Сохранить» нет.": "Everything saves itself — there is no Save button.",
  "Запуск": "Startup",
  "Запускать вместе с Windows": "Start with Windows",
  "Обои появятся сразу после входа. Окно настроек при этом не открывается.": "The wallpaper appears right after sign-in. The settings window doesn't open.",
  "Выключить обои": "Turn wallpaper off",
  "Вернуть обычные обои Windows. Включить снова — кнопкой «Добавить обои» или из меню «Пуск».": "Bring back the usual Windows wallpaper. Turn it on again with “Add wallpaper” or from the Start menu.",
  "Выключить": "Turn off",
  "Горячие клавиши": "Hotkeys",
  "Пауза и продолжение": "Pause and resume",
  "Следующие обои": "Next wallpaper",
  "Внешний вид": "Appearance",
  "Тема": "Theme",
  "Тёмная, чёрная (для OLED-экранов) или светлая.": "Dark, black (for OLED screens) or light.",
  "Тёмная": "Dark",
  "Чёрная": "Black",
  "Светлая": "Light",
  "Акцентный цвет": "Accent color",
  "Кнопки, прогресс и переключатели.": "Buttons, progress and switches.",
  "Прозрачность окна": "Window transparency",
  "Сквозь окно размыто видны обои. Mica и Acrylic работают только в Windows 11.": "The wallpaper shows through the window, blurred. Mica and Acrylic work on Windows 11 only.",
  "Анимации": "Animations",
  "Отключите для слабых ПК.": "Turn off on slow PCs.",
  "Язык и обновления": "Language & updates",
  "Язык": "Language",
  "Как в Windows": "Same as Windows",
  "Проверять обновления при запуске": "Check for updates on start",
  "Программа спросит у GitHub номер последней версии. Больше ничего не отправляется.": "The app asks GitHub for the latest version number. Nothing else is sent.",
  "Спросить": "Ask",
  "Данные": "Data",
  "Сбросить настройки": "Reset settings",
  "Тема, цвет, звук и экономия вернутся к стандартным. Список обоев останется.": "Theme, color, sound and saving go back to defaults. Your wallpaper list stays.",
  "Сбросить": "Reset",
  "Сбросить настройки?": "Reset settings?",
  "Настройки сброшены": "Settings reset",
  "Живые обои, которые не тормозят компьютер. Написано на Rust.": "Live wallpaper that doesn't slow your PC down. Written in Rust.",
  "Обновления": "Updates",
  "Новые версии ставятся прямо из программы.": "New versions install right from the app.",
  "Проверить": "Check",
  "Discord-сервер": "Discord server",
  "Новости, помощь и другие утилиты Proryv.": "News, help and other Proryv tools.",
  "Открыть": "Open",
  "Лицензия": "License",
  "Движок": "Engine",
  "Принципы": "Principles",
  "Бесплатно. Навсегда": "Free. Forever",
  "Как и все утилиты Proryv — без подписок, платных версий и «премиума».": "Like all Proryv tools — no subscriptions, paid versions or “premium”.",
  "Игры важнее обоев": "Games come first",
  "Игра или окно на весь экран — обои на паузе и выгружены из памяти.": "A game or full-screen window — the wallpaper is paused and unloaded from memory.",
  "Ваши обои Windows не трогаем": "Your Windows wallpaper stays untouched",
  "Живые обои рисуются поверх. Выключили программу — на месте ваша обычная картинка.": "Live wallpaper is drawn on top. Turn the app off — your usual picture is back.",
  "Без рекламы и телеметрии": "No ads or telemetry",
  "Открытый код, никакого сбора данных.": "Open source, no data collection.",
  "Проверяем…": "Checking…",
  "Скачиваем…": "Downloading…",
  "Установлена последняя версия": "You have the latest version",
  "Проверять обновления?": "Check for updates?",
  "Проверять": "Check",
  "При запуске Proryv Wallpaper будет спрашивать у GitHub номер последней версии. Больше ничего не отправляется. Ставится обновление только по вашему нажатию.": "On start Proryv Wallpaper will ask GitHub for the latest version number. Nothing else is sent. Updates install only when you press the button.",
  "Откроется Discord": "Discord will open"
};

function resolveLang(v) {
  if (v === "ru" || v === "en") return v;
  return /^(ru|be|uk|kk)/i.test(navigator.language || "ru") ? "ru" : "en";
}
// Язык известен сразу, ещё до чтения настроек; при смене окно перезагружается.
let savedLang = "system";
try { savedLang = localStorage.getItem("lang") || "system"; } catch {}
const LANG = resolveLang(savedLang);
const LOC = LANG === "en" ? "en-US" : "ru-RU";
document.documentElement.lang = LANG;

const L = (ru, en) => (LANG === "en" ? en : ru);
function t(s) {
  if (LANG !== "en") return s;
  return EN[s.trim().replace(/\s+/g, " ")] ?? s;
}

function trNode(n) {
  if (n.nodeType === 3) {
    const p = n.parentElement;
    if (!p || !/[а-яё]/i.test(n.nodeValue) || p.closest("script, style, [data-raw]")) return;
    const v = t(n.nodeValue);
    if (v !== n.nodeValue) n.nodeValue = v;
    return;
  }
  if (n.nodeType !== 1 || n.closest("[data-raw]")) return;
  for (const a of ["placeholder", "title"]) {
    const v = n.getAttribute(a);
    if (v && t(v) !== v) n.setAttribute(a, t(v));
  }
  n.childNodes.forEach(trNode);
}
if (LANG === "en") {
  trNode(document.body);
  new MutationObserver((list) => list.forEach((m) => (m.type === "characterData" ? trNode(m.target) : m.addedNodes.forEach(trNode))))
    .observe(document.body, { subtree: true, childList: true, characterData: true });
}
