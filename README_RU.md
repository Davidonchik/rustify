<p align="center">
  <img src="assets/rustify_logo.png" width="104" alt="Логотип Rustify">
</p>

<h1 align="center">Rustify</h1>

<p align="center">
  <strong>Независимый нативный клиент Spotify, написанный на Rust — с собственным движком воспроизведения, каталогом и интерфейсом Liquid Glass.</strong>
</p>

<p align="center">
  <a href="README.md">English</a>
  &nbsp;·&nbsp;
  <strong>Русский</strong>
</p>

<p align="center">
  <a href="https://github.com"><img src="https://shields.io" alt="Последний релиз"></a>
  <img src="https://shields.io" alt="Платформы: Windows, Linux, macOS">
  <img src="https://shields.io" alt="Rust 2021">
  <a href="LICENSE"><img src="https://shields.io" alt="Лицензия MIT"></a>
  <a href="https://buymeacoffee.com"><img src="https://shields.io" alt="Buy Me a Coffee"></a>
  <a href="https://t.me"><img src="https://shields.io" alt="Telegram: @rustify_official"></a>
</p>

<p align="center">
  <a href="#скачать"><strong>Скачать</strong></a>
  &nbsp;·&nbsp;
  <a href="https://buymeacoffee.com"><strong>Угостить кофе</strong></a>
  &nbsp;·&nbsp;
  <a href="https://t.me">Telegram</a>
  &nbsp;·&nbsp;
  <a href="LINUX.md">Заметки для Linux</a>
  &nbsp;·&nbsp;
  <a href="MACOS.md">Заметки для macOS</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="Главный экран Rustify" width="100%">
</p>

Rustify не связан со Spotify AB. Воспроизведение, авторизация, каталог, кэширование и обработка звука реализованы внутри этого проекта; приложению не требуется установленный официальный клиент Spotify.

## Скриншоты

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/don-toliver.png" alt="Страница исполнителя — Don Toliver">
      <br>
      <sub><b>Страницы исполнителей</b> — популярные треки, альбомы, синглы, биография и значки верификации</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/equalizer.png" alt="Эквалайзер — 6-полосный базовый режим с эффектом Underwater">
      <br>
      <sub><b>Эквалайзер и эффекты</b> — 6/12 полос, пресеты, автопредусиление, лимитер, анализатор спектра и эффекты</sub>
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
      <a href="https://github.com"><img src="docs/downloads/download.svg" width="154" alt="Скачать Rustify для Windows"></a>
      <br><br>
      <a href="#установка-в-windows">Как установить</a>
    </td>
    <td align="center" valign="top" width="30%">
      <br>
      <img src="docs/downloads/macos.svg" width="60" alt=""><br>
      <strong>macOS</strong><br>
      <sub>Apple silicon и Intel · 12+</sub><br><br>
      <a href="https://github.com"><img src="docs/downloads/download.svg" width="154" alt="Скачать Rustify для macOS (DMG)"></a>
      <br><br>
      <a href="MACOS.md#running-on-a-mac">Первый запуск</a>
    </td>
    <td align="center" valign="top" width="40%">
      <br>
      <img src="docs/downloads/linux.svg" width="60" alt=""><br>
      <strong>Linux</strong><br>
      <sub>x86_64 · glibc 2.39+</sub><br><br>
      <a href="https://github.com"><b>Ubuntu / Debian</b> · DEB</a><br>
      <a href="https://github.com"><b>Fedora</b> · RPM</a><br>
      <a href="https://github.com"><b>Arch / Manjaro</b> · PKG</a><br>
      <a href="https://github.com"><b>Другие дистрибутивы</b> · AppImage</a>
    </td>
  </tr>
</table>

<p align="center">
  <a href="https://github.com">Rustify 0.1.6</a>
  &nbsp;·&nbsp; <a href="https://github.com">Портативная версия для Windows</a>
  &nbsp;·&nbsp; <a href="https://github.com">ZIP для macOS</a>
  &nbsp;·&nbsp; <a href="https://github.com">tar.gz для Linux</a>
  &nbsp;·&nbsp; <a href="https://github.com">Контрольные суммы SHA-256</a>
</p>

<details>
<summary><strong>Команды терминала для Linux</strong> · Скачивание и установка по дистрибутивам</summary>

Выберите один из блоков. Пакеты добавят Rustify в меню приложений. AppImage запускается из папки, в которую вы его сохранили.

**Ubuntu 24.04+ / Debian 13+**

```sh
curl -fLO https://github.com &&
sudo apt install ./rustify_0.1.6_amd64.deb
```

**Fedora**

```sh
curl -fLO https://github.com &&
sudo dnf install ./rustify-0.1.6-1.x86_64.rpm
```

**Arch Linux / Manjaro**

```sh
curl -fLO https://github.com &&
sudo pacman -U ./rustify-0.1.6-1-x86_64.pkg.tar.zst
```

**AppImage** · Права root не требуются

```sh
curl -fLo Rustify.AppImage https://github.com &&
chmod +x Rustify.AppImage &&
./Rustify.AppImage
```

Для установки только для текущего пользователя распакуйте архив Linux tar.gz и запустите `./install.sh` внутри распакованной папки. Зависимости времени выполнения и инструкции по сборке смотрите в [руководстве для Linux](LINUX.md).

</details>
<!-- downloads:end -->

### NixOS / Nix (flake)

Пользователи NixOS и Nix могут собрать или запустить Rustify напрямую из ветки `main` при включённых флейках (flakes):

```sh
nix run github:Davidonchik/rustify
```

Установить в свой профиль:

```sh
nix profile install github:Davidonchik/rustify
```

Или добавить в качестве входного флейка (flake input):

```nix
inputs.rustify.url = "github:Davidonchik/rustify";
# ...
environment.systemPackages = [ inputs.rustify.packages.${pkgs.system}.default ];
```

Пакеты `.deb`, `.rpm`, Arch, AppImage и `.tar.gz` остаются стандартными вариантами загрузки для остальных дистрибутивов Linux.

## Возможности

- Вход через OAuth Device Flow;
- Главная страница с фильтрами, поиск, медиатека, плейлисты, альбомы, исполнители и подкасты;
- очередь воспроизведения, перемешивание, повтор, автовоспроизведение и плавные переходы между треками;
- поточное воспроизведение Ogg Vorbis, FLAC и локальных файлов с небольшим аудиобуфером и дисковым кэшем;
- эквалайзер Basic/Pro (6/12 полос), пресеты, автопредусиление, лимитер, анализатор спектра и эффекты: Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb;
- тексты песен, Canvas и Discord Rich Presence со встроенным приложением;
- системные мультимедийные клавиши и управление с гарнитуры: SMTC в Windows, MPRIS2 в Linux, Now Playing в macOS;
- Spotify DJ для подходящих аккаунтов Premium: откройте DJ рядом с ползунком громкости, затем введите запрос, выберите подсказку или позвольте DJ выбрать самому. Голосовые вставки DJ идут в обход музыкального эквалайзера. Используйте **Skip speech**, чтобы пропустить одну вставку, или **Auto-skip voice**, чтобы пропускать их все автоматически;
- [Spotify Connect (бета)](#spotify-connect-бета) для двустороннего управления воспроизведением и переключения устройств;
- автообновления из GitHub Releases во всплывающей панели в стиле iOS: **Update Now / Not Now**, индикатор загрузки/пауза и проверка контрольной суммы SHA-256;
- единственный запущенный экземпляр: повторный запуск Rustify выводит открытое окно на передний план, а переустановка автоматически закрывает его;
- Windows: установщик для текущего пользователя и портативный `.exe`; Linux: `.deb`, `.rpm`, `.pkg.tar.zst`, AppImage, `.tar.gz` и NixOS/Nix flake; macOS: универсальные `.dmg` и `.zip`.

## Discord Rich Presence

Откройте десктопное приложение Discord и включите **Settings → Discord Rich Presence → Share listening activity** в Rustify. Rustify использует собственное зарегистрированное приложение Discord (`1583970475883626640`) через [настольный RPC Discord](https://discord.com). Токен бота или отдельный лаунчер не требуются.


