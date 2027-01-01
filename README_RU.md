<p align="center">
  <img src="assets/rustify_logo.png" width="104" alt="Логотип Rustify">
</p>

<h1 align="center">Rustify</h1>

<p align="center">
  <a href="README.md">English</a>
  &nbsp;·&nbsp;
  <strong>Русский</strong>
</p>

<p align="center">
  <strong>Независимый нативный клиент Spotify на Rust — с собственным движком воспроизведения, каталогом и интерфейсом Liquid Glass.</strong>
</p>

<p align="center">
  <a href="https://github.com/Davidonchik/rustify/releases/latest"><img src="https://img.shields.io/github/v/release/Davidonchik/rustify?style=flat-square&label=release" alt="Последний релиз"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-5A67D8?style=flat-square" alt="Платформы: Windows, Linux, macOS">
  <img src="https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
  <a href="LICENSE">MIT + Rustify License</a> · <a href="docs/licensing-v1/THIRD-PARTY-NOTICES.md">Лицензии компонентов</a>
  <a href="https://buymeacoffee.com/Davidonchik"><img src="https://img.shields.io/badge/Buy%20Me%20a%20Coffee-FFDD00?style=flat-square&amp;logo=buymeacoffee&amp;logoColor=black" alt="Buy Me a Coffee"></a>
  <a href="https://t.me/rustify_official"><img src="https://img.shields.io/badge/Telegram-@rustify__official-26A5E4?style=flat-square&amp;logo=telegram&amp;logoColor=white" alt="Telegram: @rustify_official"></a>
</p>

<p align="center">
  <a href="#скачать"><strong>Скачать</strong></a>
  &nbsp;·&nbsp;
  <a href="https://buymeacoffee.com/Davidonchik"><strong>Угостить кофе</strong></a>
  &nbsp;·&nbsp;
  <a href="https://t.me/rustify_official">Telegram</a>
  &nbsp;·&nbsp;
  <a href="LINUX.md">Заметки для Linux</a>
  &nbsp;·&nbsp;
  <a href="MACOS.md">Заметки для macOS</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="Главный экран Rustify" width="100%">
</p>

Rustify не связан со Spotify AB. Воспроизведение, вход, каталог, кэширование и обработка звука реализованы внутри этого проекта; приложению не нужен установленный официальный клиент Spotify.

## Скриншоты

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/artist.png" alt="Страница исполнителя — Juno Vale">
      <br>
      <sub><b>Страницы исполнителей</b> — популярные треки, альбомы, синглы, биография и значки верификации</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/equalizer.png" alt="Эквалайзер — 6-полосный Basic с эффектом Underwater">
      <br>
      <sub><b>Эквалайзер и эффекты</b> — 6/12 полос, пресеты, автопредусиление, лимитер, спектр и эффекты</sub>
    </td>
  </tr>
</table>

## Скачать

<!-- downloads:start -->
<table align="center">
  <tr>
    <td align="center" valign="top" width="30%">
      <br>
      <img src="docs/downloads/windows.svg" width="60" alt=""><br>
      <strong>Windows</strong><br>
      <sub>x64 · Установщик</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-windows-x86_64-Setup.exe"><img src="docs/downloads/download.svg" width="154" alt="Скачать Rustify для Windows"></a>
      <br><br>
      <a href="#установка-в-windows">Как установить</a>
    </td>
    <td align="center" valign="top" width="30%">
      <br>
      <img src="docs/downloads/macos.svg" width="60" alt=""><br>
      <strong>macOS</strong><br>
      <sub>Apple silicon и Intel · 12+</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-macos-universal.dmg"><img src="docs/downloads/download.svg" width="154" alt="Скачать Rustify для macOS (DMG)"></a>
      <br><br>
      <a href="MACOS.md#running-on-a-mac">Первый запуск</a>
    </td>
    <td align="center" valign="top" width="40%">
      <br>
      <img src="docs/downloads/linux.svg" width="60" alt=""><br>
      <strong>Linux</strong><br>
      <sub>x86_64 · glibc 2.39+</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify_0.2.4_amd64.deb"><b>Ubuntu / Debian</b> · DEB</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-1.x86_64.rpm"><b>Fedora</b> · RPM</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-1-x86_64.pkg.tar.zst"><b>Arch / Manjaro</b> · PKG</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-x86_64.AppImage"><b>Другие дистрибутивы</b> · AppImage</a>
    </td>
  </tr>
</table>

<p align="center">
  <a href="https://github.com/Davidonchik/rustify/releases/tag/v0.2.4">Rustify 0.2.4</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-windows-x86_64.exe">Портативная версия для Windows</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-macos-universal.zip">ZIP для macOS</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-linux-x86_64.tar.gz">tar.gz для Linux</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/SHA256SUMS.txt">Контрольные суммы SHA-256</a>
</p>

<details>
<summary><strong>Команды терминала для Linux</strong> · Скачивание и установка по дистрибутивам</summary>

Выберите один из блоков. Пакеты добавят Rustify в меню приложений. AppImage запускается из папки, в которую вы его сохранили.

**Ubuntu 24.04+ / Debian 13+**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify_0.2.4_amd64.deb &&
sudo apt install ./rustify_0.2.4_amd64.deb
```

**Fedora**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-1.x86_64.rpm &&
sudo dnf install ./rustify-0.2.4-1.x86_64.rpm
```

**Arch Linux / Manjaro**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-1-x86_64.pkg.tar.zst &&
sudo pacman -U ./rustify-0.2.4-1-x86_64.pkg.tar.zst
```

**AppImage** · Права root не нужны

```sh
curl -fLo Rustify.AppImage https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-x86_64.AppImage &&
chmod +x Rustify.AppImage &&
./Rustify.AppImage
```

Для установки только для текущего пользователя распакуйте архив Linux tar.gz и запустите `./install.sh` внутри распакованной папки. Зависимости времени выполнения и инструкции по сборке смотрите в [руководстве для Linux](LINUX.md).

</details>
<!-- downloads:end -->

### NixOS / Nix (flake)

> Перед распространением сборок проверьте [условия сторонних компонентов](docs/licensing-v1/THIRD-PARTY-NOTICES.md).

Команды ниже предназначены для разработчиков с разрешением. В Nix необходимо разрешить обработку несвободного пакета.

```sh
nix run github:Davidonchik/rustify
```

Установить в свой профиль:

```sh
nix profile install github:Davidonchik/rustify
```

Или добавить как flake input:

```nix
inputs.rustify.url = "github:Davidonchik/rustify";
# ...
environment.systemPackages = [ inputs.rustify.packages.${pkgs.system}.default ];
```

Пакеты `.deb`, `.rpm`, Arch, AppImage и `.tar.gz` остаются стандартными вариантами загрузки для остальных дистрибутивов Linux.

Автопубликация сборок из исходников в AUR отключена. См. [LINUX.md](LINUX.md).

## Возможности

- вход через OAuth Device Flow;
- главная страница с фильтрами, поиск, медиатека, плейлисты, альбомы, исполнители и подкасты;
- очередь воспроизведения, перемешивание, повтор, автовоспроизведение и плавные переходы между треками;
- поточное воспроизведение Ogg Vorbis, FLAC и локальных файлов с небольшим аудиобуфером и дисковым кэшем;
- выбор качества потока: Auto, Lossless, High (320 kbps), Normal (160 kbps) и Low (96 kbps);
- эквалайзер Basic/Pro (6/12 полос), пресеты, автопредусиление, лимитер, анализатор спектра и эффекты: Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb;
- три версии интерфейса — Spotify, Liquid Glass и Apple Music: выбор при первом запуске и на странице **Themes**;
- 39 языков, при первом запуске выбирается язык системы;
- [темы](#темы): три образа интерфейса, галерея цветовых тем от людей и CSS для собственных изменений;
- микс: песни плейлиста переходят друг в друга в такт, с темпом, тональностью и редактором каждого перехода;
- тексты песен из Spotify и LRCLIB с подсветкой по словам, по строкам или заливкой;
- Canvas и Discord Rich Presence со встроенным приложением;
- системные мультимедийные клавиши и управление с гарнитуры: SMTC в Windows, MPRIS2 в Linux, Now Playing в macOS;
- свои сочетания клавиш в Rustify и в других окнах: включите **Настройки → Клавиатура → Горячие клавиши в других окнах**;
- Spotify DJ для подходящих аккаунтов Premium: откройте DJ рядом с ползунком громкости, затем введите запрос, выберите подсказку или позвольте DJ выбрать самому. Голосовые вставки DJ идут в обход музыкального эквалайзера. Используйте **Skip speech**, чтобы пропустить одну вставку, или **Auto-skip voice**, чтобы пропускать их все автоматически;
- [Spotify Connect (бета)](#spotify-connect-бета) для двустороннего управления воспроизведением и переключения устройств;
- автообновления из GitHub Releases в панели в стиле iOS: **Update Now / Not Now**, прогресс загрузки/пауза и проверка контрольной суммы SHA-256;
- единственный запущенный экземпляр: повторный запуск Rustify выводит открытое окно на передний план, а переустановка автоматически закрывает его;
- Windows: установщик для текущего пользователя и портативный `.exe`; Linux: `.deb`, `.rpm`, `.pkg.tar.zst`, AppImage, `.tar.gz`, Flatpak, Snap, AUR и NixOS/Nix flake; macOS: универсальные `.dmg` и `.zip`.

## Темы

**Themes** в боковой панели или палитра в верхней панели версии Spotify открывает галерею:

- **Themes** — это целые образы интерфейса: где расположены элементы, как они нарисованы и как двигаются. Они написаны на Rust и входят в приложение. Spotify и Liquid Glass — наши, а Apple Music от [Glongq](https://github.com/Glongq) выглядит и работает как приложение на Mac, в светлой или тёмной теме. Нажатие на карточку открывает её страницу с картинками, а **Use theme** на картинке включает тему. У каждой темы есть свои настройки на вкладке **Appearance** — например, стекло, скругления и размеры, рядом с масштабом и производительностью.
- **Color themes** меняют только цвета. Каждая тема хранит выбранные для неё цвета; **Default** возвращает цвета самой темы. В Liquid Glass фон берётся из обложки музыки или из цветовой темы, если так больше нравится.

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/themes.png" alt="Themes — три образа интерфейса и галерея цветовых тем">
      <br>
      <sub><b>Themes</b> — Spotify, Liquid Glass и Apple Music вместе с галереей цветовых тем</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/colors.png" alt="Цветовые темы — у каждой темы своя палитра">
      <br>
      <sub><b>Цветовые темы</b> — у каждой темы своя палитра; измените готовую или создайте свою</sub>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/appearance.png" alt="Настройки темы — скругления, размеры и параметры каждой темы">
      <br>
      <sub><b>Настройки темы</b> — скругления, размеры, стекло и параметры каждой темы</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/apple-music.png" alt="Тема Apple Music">
      <br>
      <sub><b>Apple Music</b> — светлая или тёмная тема со своей раскладкой и управлением</sub>
    </td>
  </tr>
</table>

**New color theme** создаёт свою тему из текущих цветов. Их можно изменить на её странице, а **Suggest for everyone** предлагает тему в GitHub. Новая тема — это pull request с кодом на Rust, и она появляется у всех со следующей версией. **Copy guide for an AI** копирует инструкцию для ассистента по темам обоих типов. Подробнее — в [themes/README.md](themes/README.md).

**Custom CSS** в конце страницы — для собственных изменений, которые ложатся поверх любой темы.

Rustify загружает галерею и её картинки из этого репозитория при открытии страницы. В её файлах только числа и цвета, они не могут выполнять код или что-либо загружать.

## Discord Rich Presence

Откройте десктопное приложение Discord и включите **Settings → Discord Rich Presence → Share listening activity** в Rustify. Rustify использует собственное зарегистрированное приложение Discord (`1583970475883626640`) через [настольный RPC Discord](https://docs.discord.com/developers/discord-social-sdk/development-guides/setting-rich-presence#rich-presence-without-authentication). Токен бота или отдельный лаунчер не нужны.

Активность показывает название трека, исполнителя и прогресс воспроизведения. Для публичных треков и эпизодов Spotify нажатие на название или обложку открывает их в Spotify. Кнопка **GitHub** открывает [репозиторий Rustify](https://github.com/Davidonchik/rustify). Discord показывает эту кнопку только другим пользователям. При паузе или остановке активность исчезает. Когда воспроизведение продолжается, она снова показывает текущую позицию в треке. Кто её видит, зависит от настроек Activity Privacy в Discord.

Настройка **Показывать в Discord как** определяет, чью активность показывает Discord:

- **Rustify** (по умолчанию): активность, описанная выше. Spotify Connect при этом использует приватную сессию, поэтому рядом не появляется карточка самого Spotify.
- **Spotify**: обычная активность Spotify, её же читают сервисы вроде Lanyard. Сам Rustify в Discord ничего не отправляет. Привяжите Spotify в Discord в разделе **Интеграции**, включите там показ в статусе и не выключайте Spotify Connect (бета) в Rustify.

В обоих случаях прослушивания могут попадать в историю Spotify, Last.fm и Wrapped.

## Spotify Connect (бета)

Войдите в один и тот же аккаунт Spotify на обоих устройствах и включите **Settings → Playback → Spotify Connect (beta)** в Rustify.

- Чтобы управлять Rustify с телефона, выберите **Rustify** в списке устройств Spotify.
- Чтобы управлять другим устройством из Rustify, запустите воспроизведение на нём и используйте панель плеера Rustify.
- Чтобы перенести воспроизведение, нажмите **Устройства** в панели плеера и выберите устройство.
- Чтобы в Rustify играло одно, а в приложении Spotify другое, выключите **Синхронизацию** внизу той же панели. Это тот же переключатель, что и в настройках.

Удалённое управление громкостью зависит от устройства. Если ползунок неактивен, изменяйте громкость на устройстве, которое воспроизводит музыку.

## Прокси

Прокси выбирается в **Settings → Proxy** или кнопкой **Proxy settings** на экране входа:

- **Auto** (по умолчанию) берёт системный прокси в Windows и macOS, а также переменные `HTTPS_PROXY` и `ALL_PROXY` в любой системе. PAC-скрипты и системный прокси, где указан только SOCKS, не читаются.
- **No proxy** всегда подключается напрямую.
- **HTTP**, **SOCKS4** и **SOCKS5** требуют хост и порт. Для HTTP и SOCKS5 можно указать имя пользователя и пароль. SOCKS5-прокси сам определяет адреса по именам, при SOCKS4 это делает ваша система.

**Apply and reconnect** останавливает воспроизведение и текущие загрузки и заново подключается к Spotify. Выбор действует на всё, что загружает Rustify, включая Spotify Connect и обновления. Пароль хранится так же, как вход в аккаунт: в Windows и macOS зашифрован, в Linux лежит в файле, доступном только вам.

## Установка в Windows

Запустите портативный `.exe` напрямую или установите Rustify в свой аккаунт Windows через **Setup**.

Откройте **Setup** или выберите **Settings → Install Rustify** в портативной копии. Папка по умолчанию — `%LOCALAPPDATA%\Programs\Rustify`. Нажмите на индикатор свободного места, чтобы выбрать другой диск, или **Browse**, чтобы указать папку. Полоса показывает, сколько места занято. Setup добавляет ярлык в меню «Пуск» и по умолчанию ярлык на рабочем столе. После установки Rustify запускается автоматически. Скачанный установщик можно удалить.

Обновления заменяют `Rustify.exe` на месте и один раз показывают краткий список изменений на главной странице. Переустановка закрывает все открытые окна Rustify перед заменой приложения, а повторный запуск уже открытого Rustify выводит его окно на передний план. Чтобы удалить приложение, откройте **Settings → Apps → Installed apps** в Windows. Удаление сохраняет локальные данные и вход в аккаунт. Если нужно удалить и сохранённую сессию Rustify, сначала выйдите из аккаунта.

## Платформы

| ОС | Сборка / запуск |
| --- | --- |
| Windows | `cargo build --locked --release --workspace`, затем запустите `target\release\Rustify.exe`. Команда `.\scripts\package-windows.ps1` создаёт оба файла для скачивания в `dist\windows`. |
| Linux | Соберите из исходников командой `cargo build --release --workspace`; зависимости и инструкции — в [LINUX.md](LINUX.md) |
| macOS | Workflow `.github/workflows/release.yml` собирает универсальные бандлы `.app`/`.dmg`/`.zip`; см. [MACOS.md](MACOS.md) |

## Сборка из исходников

> Перед распространением сборок проверьте [условия сторонних компонентов](docs/licensing-v1/THIRD-PARTY-NOTICES.md).

Нужны Rust (edition 2021) и системные библиотеки для звука и графики:

- Linux: `libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libvulkan-dev`, `libssl-dev`, `build-essential`, `pkg-config`;
- macOS: Xcode Command Line Tools (CI использует `macos-15-intel`);
- Windows: инструменты MSVC и Windows SDK.

```sh
cargo build --release --workspace
cargo test --offline --workspace
```

## Поддержка

Rustify — бесплатный независимый проект. Если он вам полезен, поддержите разработку на [Buy Me a Coffee](https://buymeacoffee.com/Davidonchik).

## Сообщество

Обновления и обсуждение: [Telegram — @rustify_official](https://t.me/rustify_official).

## Данные и конфиденциальность

В Windows Rustify может использовать вход официального приложения Spotify, поэтому вы можете оказаться в аккаунте без ввода кода. Так происходит, если вы ещё не входили в Rustify, если в обоих приложениях один и тот же аккаунт или если Spotify завершил собственный сеанс Rustify. Для этого читается файл `%LOCALAPPDATA%\Spotify\dbrts`. Rustify никогда его не изменяет, а данные входа отправляет только в Spotify. После выхода из аккаунта в Rustify приложение не входит само, пока вы снова не войдёте.

Spotify Connect включён по умолчанию. Он регистрирует эту установку в Spotify и передаёт состояние воспроизведения: текущий трек Spotify, позицию, громкость и следующие треки. Локальные файлы исключены. Отключить его можно в **Settings → Playback** или под списком устройств.

При включённом Connect Rustify также отправляет в Spotify сведения о завершённых прослушиваниях (недавно прослушанное / историю, сводки потоков и присутствие в listening-activity), чтобы разделы Recents, Last.fm и статистика совпадали с официальным клиентом. Он отправляет два события воспроизведения, а также обновления точки возобновления и присутствия за одно прослушивание, а не полный поток телеметрии десктопного клиента.

Для диагностики Rustify хранит локальный `connect.log` в папке данных. В нём записываются метки времени, события подключения и воспроизведения, коды статусов и задержки повторов. Файл сбрасывается при размере 64 KiB и не содержит токенов, ID устройств и сведений о треках.

Токены и настройки хранятся локально:

- Windows: `%LOCALAPPDATA%\rustify`
- Linux: `~/.local/share/rustify` (`$XDG_DATA_HOME/rustify`)
- macOS: `~/Library/Application Support/rustify`

Токены, ключи и `session.json` никогда не коммитятся в репозиторий.

## Подпись кода

Подпись Windows-сборок зависит от разрешения на подписание включённых компонентов. Проверяйте подпись самого файла и [политику подписи](CODE_SIGNING.md).

## Ограничения

- Widevine / MP4-видеодорожки (клипы, видеоподкасты) не поддерживаются;
- аудиокниги на бесплатном аккаунте могут требовать Premium (PlayPlay license 403);
- Connect экспериментальный. Удалённое изменение очереди, локальное сетевое сопряжение и Jam недоступны;
- Spotify DJ проигрывает голосовые вставки между треками.

## Лицензия и сторонние ресурсы

Базовый код Rustify и обычные исправления доступны под [MIT](LICENSE). Сохраняйте текст лицензии и уведомления об авторских правах. [Rustify Public Source and Binary License v1.0](docs/licensing-v1/LICENSE.md) действует только для авторского кода из приложения A.1. Сейчас в нём указаны движок PlayPlay в `crates/rustify-core/src/playplay/block.rs`, `crates/rustify-core/src/playplay/mod.rs` и `crates/rustify-core/src/playplay/winvm.rs`, а также `crates/rustify/src/winter.rs` и `crates/rustify/src/winter/snow.rs`. Личная некоммерческая сборка и запуск разрешены. Для переноса этих модулей в другой проект и распространения их копий, включая сборки с ними, требуется письменное разрешение, если у вас нет самостоятельного права на это. См. [историю лицензирования](docs/LICENSING.md).

Готовые сборки включают материалы с отдельными условиями. Среди них снимок и таблицы PlayPlay, полученные из Windows-клиента Spotify 1.3.14.3042, шрифты на основе Onest под SIL OFL 1.1, компоненты Symphonia под MPL 2.0, данные IPADIC и Unihan. Перед распространением сборки проверьте [лицензии компонентов](docs/licensing-v1/THIRD-PARTY-NOTICES.md).

Rustify — независимый неофициальный клиент. Spotify не является разработчиком или спонсором проекта. Лицензия Rustify не предоставляет права на сервис, товарные знаки или контент Spotify.

### Лицензия и разрешения

Через [официальную форму Rustify](https://contact.rustify.fearlink.cc/) можно запросить письменное разрешение, проверить выданное разрешение или отправить юридическое уведомление. Сам запрос не даёт разрешения.

Откройте **Настройки → Посмотреть лицензию** или запустите `Rustify --license`, чтобы сохранить документы. Команда `rustify-cli --license` выводит их в терминал.
