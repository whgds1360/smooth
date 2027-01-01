# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Smooth: what they will notice, in plain words.

## 0.4.11

Скачайте только **smooth-windows-10.exe**. [Плагин живых обоев](https://github.com/CactusInHawaii/smooth-plugins) теперь распространяется отдельно. Чтобы установить его из 0.4.10, сначала обновите Smooth.

- В настройках плагина видны источники загрузки. Можно указать репозиторий или релиз GitHub с той же проверенной копией плагина. Движок Frame Rust скачивается отдельно с GitHub разработчика.
- В новой конфигурации включены виджет обоев и запуск вместе с Windows. Сохранённые настройки остаются без изменений.
- Ползунки прокрутки можно тянуть мышью. В «О программе» доступны установка для текущего пользователя и открытие папки Smooth. Установленную копию можно удалить через параметры Windows.
- В настройках Frame Rust можно открыть его папку в Проводнике.

Download only **smooth-windows-10.exe**. The optional [wallpaper plugin](https://github.com/CactusInHawaii/smooth-plugins) has moved. Update Smooth before installing it. A custom GitHub repository or release must supply the same verified plugin binary.

## 0.4.10

Для установки Smooth скачайте только **smooth-windows-10.exe**. Живые обои — необязательный плагин. Smooth предложит доустановить его при запуске или через «Настройки → Плагины». После этого можно отдельно скачать Frame Rust 3.9.0 или указать его папку. Файл smooth-frame-plugin.exe загружает сам Smooth, запускать его вручную не нужно.

- Библиотека скачанных обоев, избранное, сортировка и прокрутка длинных названий при наведении.
- Настройки обоев прямо в виджете, со сворачиваемыми разделами по заголовкам автора.
- Новая интеграция проверялась только на Windows 10. Windows 11 пока не проверена.

Download **smooth-windows-10.exe** only. The optional live wallpaper plugin is installed separately from Settings → Plugins. Then download Frame Rust or select its existing folder. Do not run smooth-frame-plugin.exe manually.

The optional plugin is a modified Frame Rust 3.9.0 UI (GPL-3.0-only). Corresponding source and license are in frame-plugin-source.zip.

## 0.4.9

### Перемещение островков

- Перетаскивайте островки к левому краю, центру или правому краю экрана прямо на панели. Чтобы перенести островок на другую сторону экрана, потяните его от края, пока он не отсоединится.
- Соседние островки сразу занимают освободившееся место и раздвигаются там, куда вы подносите островок. При смене края интерфейс больше не перезапускается.
- Для перестановки достаточно слегка наложить один островок на другой. Исправлены рывки при перемещении больших и маленьких островков.

### Предпросмотр и музыка

- Миниатюра окна следует за значком приложения при перетаскивании. После ухода с ярлыка есть 300 мс, чтобы перейти на миниатюру или другой открытый ярлык.
- Выровнены отступы между часами и обложкой при смене порядка значков. Плеер показывает громкость в процентах, если включена соответствующая настройка.

Проверено на Windows 10 x64. На Windows 11 эту версию пока не тестировали.

## 0.4.8.1

### Smooth для Windows 10 x64

- При выделении ярлыка под островком его непрозрачность снижается до 25%. Через островок можно нажать на ярлык. При снятии выделения и во время перетаскивания обычный вид возвращается.
- Островки не занимают отдельную полосу рабочего стола. В режиме «Никогда» они остаются поверх развёрнутых окон. Настройка резервирования места убрана.
- Расположением ярлыков управляет Windows. Smooth учитывает границы островков и масштаб интерфейса.

**Проверка проводилась только на Windows 10 x64 (сборка 19045). На Windows 11 эту версию не тестировали.**

## 0.4.8

### Smooth для Windows 10 x64

- Щелчок по индикатору языка переключает раскладку. Удерживайте Win и нажимайте пробел или удерживайте Alt и нажимайте Shift, чтобы выбрать язык. В разделе «Общие» можно вернуть системное окно переключения.
- Список языков открывается по центру островка «Часы и состояние», над ним или под ним. Он появляется и поверх открытого поиска, сохраняя фокус ввода. Быстрые нажатия Win + Пробел больше не вызывают системный «Пуск».
- В настройках оформления можно отдельно выбрать анимацию появления островков и открытия панелей. Стиль анимации влияет на раскрытие и смещение панелей.
- Переходы между панелями, включая настройки, стали плавнее. При переходе между верхним и нижним рядами окно движется по прямой. Отскок ограничен свободным местом у краёв экрана.
- В режиме «Если мешает» переключение языка временно показывает ряд с часами. После выбора языка ряд снова скрывается, если его перекрывает окно. Открытый «Пуск» больше не удерживает противоположный ряд после отвода курсора.
- Исправлена повторная подсветка края экрана при движении мыши внутри календаря, поиска и других панелей.

## 0.4.7

### Smooth для Windows 10 x64
- Исправлена пустая рамка предпросмотра, которая оставалась под курсором после закрытия последнего окна приложения. Теперь курсор можно оставить на месте.
- Если ярлык остаётся на панели, предпросмотр сворачивается в него. Если ярлык исчезает, карточка плавно исчезает на месте.
- Если открыты другие окна этого приложения, они остаются в предпросмотре. Соседний ярлык, сдвинувшийся под неподвижный курсор, не открывает новую карточку.
- Проверка обновлений теперь распознаёт небольшие исправления с четвёртой цифрой в номере версии, например 0.4.7.1.
- При первом запуске новой версии Smooth переносит включённую запись автозагрузки на обновлённый EXE. Отключённый автозапуск остаётся выключенным.
- Для обновления с 0.4.6 откройте «О программе» и нажмите «Проверить обновления». Файл для Windows 10 — smooth-windows-10.exe.

## 0.4.6

### Smooth для Windows 10 x64
- Исправлено наложение миниатюры окна на контекстное меню ярлыка. При нажатии правой кнопки мыши предпросмотр закрывается сразу, даже во время анимации.
- Для обновления с 0.4.5 откройте «О программе» и нажмите «Проверить обновления». Файл для Windows 10 — smooth-windows-10.exe.

## 0.4.5

### Smooth для Windows 10 x64
- Поиск можно очистить крестиком прямо в строке. После очистки можно сразу продолжить ввод.
- Микрофон появился в порядке групп значков. Перетащите его, чтобы разместить отдельно. В группе с сетью и звуком он открывает быстрые настройки, отдельно переключает микрофон.
- Убрана дублирующая кнопка микрофона внизу быстрых настроек. Если Bluetooth отсутствует, звук и микрофон расположены друг под другом. При наличии Bluetooth выбор входа и выхода доступен в разделе «Звук».
- В карточке музыки кнопка динамика переключает перемотку и громкость приложения. Добавлены тонкий ползунок, закрытие карточки и смена обложки со смахиванием. Кнопки переключения треков остаются на месте. Исправлено определение Яндекс Музыки в микшере.
- Улучшены автоматическая сетка трея и привязка миниатюр окон при быстром переключении. Показ миниатюр можно отключить в общих настройках.
- В настройках панели разделены главные и дополнительные островки. Язык клавиатуры можно перемещать отдельно.
- Добавлена максимальная производительность. Кнопка параметров питания открывает схемы электропитания Панели управления.
- Обновления проверяются в whgds1360/smooth. При отключённой автоматической проверке используйте кнопку «Проверить обновления» в разделе «О программе». Файл этой сборки — smooth-windows-10.exe. Отдельная сборка для Windows 11 в этот выпуск не входит.

### Известное ограничение
- На тестовом компьютере с Windows 10 не прошла проверка прозрачности сторонних окон. Эффект может быть недоступен.

## 0.4.4

### Русский · Windows x64

- Поиск сохраняет высоту при вводе. Стрелка или прокрутка вниз раскрывает результаты, стрелка вверх сворачивает их без потери запроса.
- При отключённых «Заметках» календарь скрывает поле добавления плана и надпись «Планов нет». Существующие события остаются видны.
- Панели раскрываются из своих кнопок и возвращаются к ним при закрытии. Если кнопки больше нет, сохраняется обычная анимация закрытия.
- Меню питания раскрывается внутри «Пуска». Окно настроек открывается по центру, его можно перетаскивать за заголовок.
- Обложка трека и часы рядом с ней выделяются вместе. Погода и системные значки выделяются отдельно.
- Масштаб интерфейса меняется без пересоздания окна. Ползунки можно регулировать колёсиком при наведении.
- В настройках трея можно выбрать автоматический размер сетки или ввести число столбцов и строк от 1 до 9.

## 0.4.3

### Русский · Windows x64

Скачайте **smooth.exe**, закройте предыдущую копию через «Выйти» и запустите новый файл. Если используете автозапуск, проверьте путь к новой копии в разделе «Общие».

#### Панель и расположение островков

- В «Панель → Выравнивание» можно выбрать верхний или нижний край и общее выравнивание слева, по центру, справа или по ширине. По умолчанию островки расположены снизу по центру.
- В расширенных настройках перетаскивайте островки между списками «Вверху» и «Внизу», меняйте их порядок и выравнивание по отдельности.
- В режиме «Если мешает» каждый край реагирует на окна независимо. Когда окно доходит до верхнего ряда, нижний может оставаться видимым.
- Появился отдельный островок для перехода в настройки. Его можно отключить. В разделах без собственных параметров больше нет дублирующей настройки положения.
- Всплывающие панели открываются под верхним рядом или над нижним, оставляя островки на месте. Это касается часов, погоды, трея, «Пуска», виджетов и быстрых настроек, включая сеть, Bluetooth, звук и питание.
- При переключении панелей стеклянный фон плавно перемещается и меняет размер, а содержимое сменяется постепенно. Учитываются скорость и характер анимации Smooth и отключение анимации в Windows.
- Трей подстраивается под число видимых значков, включая мини-корзину. В строке помещается до восьми значков, неполная последняя строка выравнивается по центру.

#### Часы, музыка и быстрые настройки

- Отдельная капсула объединена с часами и состоянием. Нажмите на время или обложку, чтобы открыть музыку, таймер, концентрацию, заметки, задачи, уведомления и календарь. Шестерёнка ведёт в настройки этого островка.
- На островке часов появляются временные сообщения, коды, снимки экрана и индикатор громкости. Нажатие на погоду открывает прогноз, а на системные значки — быстрые настройки.
- Перетаскиванием меняйте порядок четырёх групп — погоды, системных значков, музыки, даты и времени. Дату и обложку можно скрыть независимо. Эквалайзер находится в центре обложки и исчезает на паузе.
- Размер интерфейса и значков трея регулируется ползунками от 88 до 130% с шагом 1%. В «Общих» можно скрыть проценты на ползунках. Это не меняет отображение заряда батареи.

#### Пуск и поиск

- Перемещайте значок Windows влево, в центр или вправо без перестановки приложений. Меню выравнивается по соответствующему краю или центру островка. Отдельная настройка центрирует его прямо над или под значком.
- Ширина меню учитывает размер островка и длину подсказки поиска. При нехватке места значки переносятся на новые строки, высота увеличивается до доступного предела, затем появляется прокрутка.
- В строке «Сетка плиток» нажмите «Авто» или введите число столбцов и строк от 1 до 9. При вводе числа включается ручной режим.
- Включите «Фон плиток приложений» для закреплённых программ и выберите прямые или закруглённые углы. Перетаскивайте значки для изменения порядка. Esc отменяет перенос. Порядок сохраняется после перезапуска.
- Закреплённые приложения, недавние файлы и все приложения можно скрывать независимо. Если скрыть все три раздела, останется строка поиска. Скрытие сохраняет закрепления и не исключает приложения из поиска.
- Обновлены русские и польские подписи. При загрузке прежних настроек сохраняются положение часов, масштаб и выбранный размер сетки.

**Ограничение Windows 10.** На сборке 19045 тест прозрачности Проводника не прошёл. Эффект стекла может не включиться. Полная совместимость с Windows 10 не подтверждена.

Файл без цифровой подписи. Встроенная проверка обновлений обращается к исходному проекту. За обновлениями этой сборки следите в Releases этого репозитория.

### English · Windows x64

Download **smooth.exe**, choose **Exit** in the previous copy, then launch the new file. If you use automatic startup, check the new location in General.

#### Bar and popovers

- Choose the top or bottom edge and left, center, right or spread alignment for all islands. The default is bottom center. Advanced settings let you drag islands between rows, reorder them and align each one independently.
- Each edge now checks window overlap independently. A window touching the top row can leave the bottom row visible.
- An optional Settings island opens preferences. Island pages no longer duplicate position controls.
- Home, weather, tray, Start, widgets and quick settings open below a top row or above a bottom row. Network, Bluetooth, sound and power follow the same edge. The islands stay in place.
- Open popovers glide between positions, resize and crossfade their contents. Transitions respect Smooth’s motion preferences and Windows reduced motion.
- The tray fits its visible icons, including the mini Recycle Bin, with up to eight icons per row and a centered final row.

#### Clock, music and controls

- The clock and status island replaces the separate pill. Click the time or cover to open music, timer, focus, stash, tasks, notifications and calendar. The gear opens the combined settings.
- The clock also shows temporary notifications, codes, screenshots and volume. Weather and system icons still open the forecast and quick settings.
- Drag to reorder weather, system icons, music and date/time. Hide the date and album cover independently. The centered equalizer disappears when playback pauses.
- Interface and tray scale sliders support 88–130% in one-percent increments. General includes a switch for slider percentages, independent of the battery percentage.

#### Start and search

- Place the Windows button on the left, in the center or on the right without reordering apps. Align the menu to the apps island or center it on the button.
- Start adapts to the island width while reserving space for the search prompt. Apps wrap and the menu grows vertically before scrolling.
- Choose Auto or enter 1–9 columns and rows directly. Enable optional pinned tile backgrounds with square or rounded corners.
- Drag pinned apps to reorder them. Press Esc to cancel. The order persists across restarts.
- Hide pinned apps, recent files and all apps independently. Hide all three for search alone. Pins and search results are preserved.
- Updated Russian and Polish labels. Existing clock placement, scale and grid preferences carry over.

**Windows 10 limitation.** The File Explorer transparency test failed on build 19045. The glass effect may not activate. Full Windows 10 compatibility has not been verified.

The executable is unsigned. The built-in updater still checks the upstream project. Follow this repository’s Releases for new builds.

## 0.4.2

### Русский · Windows 11 x64

Скачайте **smooth.exe**. Закройте предыдущую копию через «Выйти» и запустите новый файл. Если пользуетесь автозапуском, включите его заново в разделе «Общие» и проверьте настройку «Заменить панель задач».

- В разделе «Оформление» появился минималистичный режим Проводника. Он скрывает строку команд, сохраняя вкладки и адресную строку. Исправлено перекрытие первых файлов.
- Акриловое размытие можно включить отдельно для Проводника и для CMD и Windows Terminal. Для Проводника доступны нейтральный серый фон и три уровня прозрачности.
- В режимах «Когда мешает» и «Всегда скрывать» развёрнутые окна могут занимать всю высоту экрана.
- Убраны булавки с иконок открытых приложений. Закрепление сохранено.
- При входе в Windows Smooth запускается в трее без открытия настроек.

Оформление Проводника экспериментальное. Результат зависит от сборки Windows 11. Файл без цифровой подписи. Встроенная проверка обновлений пока обращается к исходному проекту. За новыми версиями этой сборки следите в Releases этого репозитория.

### English · Windows 11 x64

Download **smooth.exe**. Choose **Exit** in the previous copy, then launch the new file. If you use automatic startup, enable **Start with Windows** again in General and check **Replace the taskbar**.

- Minimal mode hides the File Explorer command bar while keeping tabs and the address bar. The command bar no longer covers the first files in the list.
- Separate acrylic controls for Explorer and terminals replace the old Mica option. Explorer uses a neutral backdrop with three transparency levels.
- Maximized windows can use the full screen height in both auto-hide modes.
- Running apps keep their pinned positions without pin badges.
- Smooth starts in the tray at sign-in without opening Settings.

Explorer styling is experimental and may vary across Windows 11 builds. The executable is unsigned. The built-in update check still points to the upstream project. Follow this repository’s Releases for updates to this build.

## 0.4.1

### Fixed

- Maximized windows end where the bar begins. The space for the bar was not kept before, so it covered their edge.
- Pinned programs like Steam and Proton VPN have their icon back, and open with a click.
- Icons of programs in the background stay in the list. Some of them, Proton VPN for one, were gone after a moment.
- Windows of programs that run as administrator come back when you click them on the bar.
- Pins keep the order they have on the Windows taskbar, also when some of the programs are open already.
- Smooth no longer closes right after its start on some versions of Windows when there are a few notifications.
- The bar no longer waits for the Windows taskbar to answer. That could make it hang, most of all on older versions of Windows 11.
- Events that repeat every month show all their dates, and "the second Tuesday" or "the last working day" are understood.

### Better

- Win+B goes to the icons of programs in the background. The arrow keys move between them, and Shift+F10 or the menu key opens their
  menu.

Most of this comes from people who found the cause or sent the fix. Thank you @sakazux, @sh-ayu, @pyrosensei, @pabloescobar-reborn,
@sivasaiboggu and @MortezaFp!

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Smooth looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
