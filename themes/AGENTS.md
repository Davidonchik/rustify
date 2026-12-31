# How to make a theme for Rustify

This guide is for an AI assistant that somebody asked for a theme, and for people who write one
themselves. Rustify is a desktop app that plays Spotify, written in Rust. Three things are easily mixed up,
so find out first which one it is:

| | What it is | Who gets it |
| --- | --- | --- |
| **A theme** | A whole look, like Spotify, Liquid Glass and Apple Music: where things are, how they are drawn and how they move. It is **written in Rust** and becomes part of the app. | Everyone, with the next version of Rustify, once its pull request is merged. [Part one](#part-one-a-theme) |
| **A color theme** | One CSS file that only names colors. Each theme keeps the color theme chosen for it. | Everyone, in the gallery, once its pull request is merged. [Part two](#part-two-a-color-theme) |
| **A change for oneself** | The settings of the theme in use, under **Themes > Appearance**, such as other corners and sizes. Or Custom CSS, which lies over every theme. | Only the person who made it. No pull request. [CUSTOM_CSS.md](https://github.com/Davidonchik/rustify/blob/main/themes/CUSTOM_CSS.md) |

**CSS does not make a theme.** A file that gives Liquid Glass other corners, sizes and colors is a change
for oneself, however good it looks. It is not taken into the project, a test turns it down, and the app only
takes the colors from it. Those alone can be proposed as a color theme.

Answer in the language the person writes in.

## Ask first

Do not start with ideas of your own. Ask this in one message, and leave out what you know already:

- **Which of the three is it?** Say what the difference is, and that a theme is a lot of work: thousands of
  lines of Rust, a build of the app, and every page to look at. Most wishes are a color theme or a change
  for oneself.
- **What is it about?** A mood, a place, a season, a film, a picture, an app they like, or a palette that
  exists.
- For a theme: **what is in another place, or works in another way**, than in Spotify, Liquid Glass and Apple Music? If
  the answer is only colors, corners and sizes, it is no theme.
- **Which colors must be in it**, and which must not? One main color is enough.
- **What should it be called?**
- **What is their user name on GitHub?** It is shown under the theme with their picture. `gh api user`
  knows it when they are signed in.

If they say "surprise me", decide yourself and tell them the idea in one sentence before you write.

Never ask for a password, a token or a code, and do not open the files Rustify keeps on their computer,
except for the themes folder. They hold the account.

## Part one: a theme

### Before you write

Read the [Rustify skill](https://github.com/Davidonchik/rustify/blob/main/.agents/skills/rustify/SKILL.md):
it has the map of the code, how to build and test it, and the rules every change follows. Then look at how
the three themes are made. `shell.rs`, `library.rs`, `pages.rs`, `playback.rs` and `stage.rs` draw Liquid
Glass, `spotify.rs`, `sidebar.rs` and `toolbar.rs` what is different in Spotify, and `apple.rs` what is
different in Apple Music.

Show the idea before the work: an [issue](https://github.com/Davidonchik/rustify/issues) with a picture or
a sketch and a few sentences. Then nobody writes thousands of lines for something that does not fit.

You need Rust, a computer that can run the app, and a way to look at its window.

### Where a theme is in the code

In the code a theme is a `Skin`. All paths are in `crates/rustify/src`, unless they say something else.

| Place | What goes there |
| --- | --- |
| `model.rs` | A new `Skin`, and its name in `Skin::ALL`. The settings keep it by the name in the code. |
| `<name>.rs` | A new module with the layout, as `spotify_layout` is in `spotify.rs` and `apple_layout` in `apple.rs`. What only your theme has is in there, and not between the lines of the others. |
| `shell.rs` | `shell` calls the layout of the theme that is on. |
| `css.rs` | The colors, as `CustomTheme::spotify()` has them, for `resolve_in`. And a function like `css::spotify()` that tells whether yours is on. |
| `ui_kit.rs` | The sizes, in `Look::usual`. Widgets are shared: reuse them, and add what is missing there. |
| `skin.rs` | The small picture and the sentence for the first start, where everybody chooses a theme. |
| `themes/<name>.css` | Not the theme, only what the Themes page and the gallery say about it: the name, the author, a description, `@base` with a name of its own, and the sizes of `Look::usual` in numbers. A test compares the two. |
| `themes.rs` | The theme in `OFFICIAL`, the list of all themes. The Themes page follows from that. `shape_editor` in `themes/editor.rs` leaves out the sliders for corners and sizes that change nothing in your theme. |
| `appearance.rs` | Your list of settings in `settings_of`. See [below](#settings-of-its-own). |
| `lab/walk.rs` | The walks that go through all themes, so that they go through yours too. |

Many places ask `css::spotify()` or `css::apple()`. Whatever is neither is drawn there as in Liquid Glass,
so go through all of them and decide for yours.

### Settings of its own

**Themes > Appearance** shows what people can change about the theme in use, and changes with the theme. Yours
may have the same settings as another theme, others, or none. Your module names them in a list, and the match
in `settings_of` leads to it:

```rust
use appearance::Setting;

pub const SETTINGS: &[Setting] = &[
    Setting::switch("rain", "Rain on the window", true),
    Setting::choice("sky", "Sky", &["Night", "Dusk", "Dawn"]),
    Setting::slider("haze", "Haze", (0., 100.), 35., "%").note("How much of the city is seen."),
    Setting::own("glass", "Glass", Desk::glass_settings),
];
```

The code of the theme asks for them where it draws:

```rust
if self.extra.theme_switch("rain") { /* … */ }
let sky = match self.extra.theme_choice("sky") { "Dusk" => dusk, "Dawn" => dawn, _ => night };
let haze = self.extra.theme_number("haze") / 100.;
```

- The rest comes by itself: the lines on the tab, the search of the settings, saving, **Reset**, and the usual
  value as long as nothing was changed. Every theme keeps its own values, also under a key that another one has.
- The first word is the key, in small letters with hyphens. It is what the settings file has, so it stays the
  same later, and so do the English words of a choice.
- `switch` has whether it is usually on, `choice` its words with the usual one first, and `slider` its ends, the
  usual number and what is written behind it. `note` adds a sentence.
- `own` is for whatever is none of these, and draws its lines itself with `setting_row`.
  `Desk::glass_settings` is one: it gives your theme the sliders for the glass, with values of its own that
  `self.extra.glass()` has.
- Corners and sizes come below the list without any work, and below them is what holds for every theme: the
  size of the interface, the covers and the performance. Do not repeat those.
- Label, note and choices need a translation in every language. A test tells which one is missing.
- A few good settings are better than one for everything. What is usual has to look right by itself.

### What a theme has to do

1. **All of the app works in it**: Home, search, playlists, albums, artists, profiles, the library, local
   files, the queue, lyrics, devices, DJ, Mix with its editor, the equalizer, settings, menus, dialogs, the
   big player, full screen and the mini player.
2. **The other themes stay as they are.** Take the same pictures before and after, and compare them.
3. **Color themes and Custom CSS go on working.** Take colors from `css::active()`, `accent_color()`,
   `text_color()` and `muted_color()`, never as fixed numbers in a page.
4. Text is easy to read, at least 4.5:1, and everything works at the smallest size of the window, with the
   keyboard and in every language. New text needs a translation in every language.
5. It draws only when something changes, like the rest of the app.
6. No logos, fonts or pictures that you may not pass on.

### Propose it

- **One pull request with the theme and nothing else.** New features, fixes and other changes that came up
  on the way get their own. A theme is large enough to read as it is.
- **Title**: `Theme: Night Drive`.
- **Description**: what it is about in a few sentences, pictures of Home, a playlist, the lyrics, the queue
  and the settings, what does not work yet, on which systems you tried it, and that an assistant wrote it,
  if one did.
- `cargo test --locked --workspace` passes, and so does the **Test** workflow on all three systems.
- The **Official** mark is for Spotify and Liquid Glass. A theme of somebody else, such as Apple Music,
  is shown with the name of its author.

Ask the person before you publish anything in their name. A theme comes to everybody with the next version
of Rustify, not on the day it is merged.

## Part two: a color theme

### What you need

| What | Why | Without it |
| --- | --- | --- |
| The themes folder on their computer | To save the file. It is `themes` in the folder that **Open folder** on the Themes page shows | Answer with the whole file in one code block. They save it as `name.css` and drop it on the window |
| Rustify, open and signed in, with a song on | To see the colors on real pages | Ask them to open it |
| A look at its window, by screenshots or control of the computer | To judge the result | Ask them for screenshots of the pages below |
| GitHub, by `gh` or a browser they are signed in to | To propose it | They press **Suggest for everyone** on the page of the color theme, which opens GitHub with the file filled in |

Look through the other files in [`themes`](https://github.com/Davidonchik/rustify/tree/main/themes) too: a
new one needs a name of its own and should not look like one of them.

### Write it, and look at it

It is one CSS file with a comment in front and variables in `:root`. Rustify does not draw a web page:
there are no elements to select, no layout, no fonts, no images, no `url()`, no `@import`, no scripts.

```css
/**
 * @name Neon Rain
 * @author your name
 * @description One or two sentences about it.
 * @version 1.0.0
 */
:root {
  --bg-top: #1b1830;
  --bg-bottom: #0c0b16;
  --bg-glow: rgba(255, 90, 160, 0.22);

  --accent: #ff7ab8;
  --text: #f5eefc;
  --muted: #b3a8c9;
  --faint: #83799b;
  --ink: #160f22;

  --surface-bg: rgba(120, 100, 180, 0.22);
  --surface-border: rgba(255, 255, 255, 0.08);

  --button-active-bg: #ff7ab8;
  --button-active-color: #160f22;
  --play-bg: #ff7ab8;
  --play-color: #160f22;
}
```

- `@name` has up to 32 letters. The file has the same name in small letters with hyphens: `neon-rain.css`.
- `@author` is a user name on GitHub, without `@`.
- `@description` says what it is about, in one or two sentences and up to 300 letters.
- `@version` starts at `1.0.0` and grows with every change that is proposed.
- `@needs` is only for a file that uses something the last release does not have yet: the version that
  has it, such as `0.3.0`. Older ones then ask for an update instead of showing half of the colors.
- There is no `@base`. That line is for the themes that come with the app.

**The background.** In Liquid Glass the blurred cover of the song lies over the background by default.
**Background of the window > From the theme** on the Themes page shows the one of the color theme. In
Spotify the gaps between the panels have the color of `--bg-top`, and the panels that of `--surface-bg`
over it.

Save the file in the themes folder. It appears on the Themes page at once, and a press puts it on. From
then on the app changes with every save. The pencil on its card leads to its page, which lists lines without
effect and colors that are hard to read. Nothing may be left there.

Then look at these, in every theme, and with the background from the theme: **Home**, a
**playlist** with a song playing, the **lyrics**, the **queue**, a **menu** by right click and the
**settings**. Ask yourself:

- Is every line of text easy to read, the grey ones too?
- Does the song that is playing stand out in its list?
- Can the main button be told from the others?
- Is it still what they asked for?

Show it to them, and go on when they like it.

### All colors

Every variable may be left out, and then that part stays as the theme has it. Colors are `#rgb`,
`#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()` or `hsla()`. Whatever is not named here has no effect.

| Variable | Value | What it colors |
| --- | --- | --- |
| `--bg-top` | color | Top of the window. The gaps between panels in Spotify. |
| `--bg-bottom` | color | Bottom of the window. Spotify has only `--bg-top`. |
| `--bg-color` | color or `linear-gradient(a, b)` | Both of them at once. |
| `--bg-glow` | color | A soft light at the top right, Liquid Glass. |
| `--wallpaper-opacity` | 0 to 1 | How much of the blurred cover is seen over the background of the theme, Liquid Glass. Nothing of it without this. |
| `--bg-overlay-opacity` | 0 to 1 | How much that cover is darkened, 1 is usual. With `--bg-image` it is how much black lies over that picture, 0.55 is usual. |
| `--bg-image` | `url("name.jpg")` | A picture behind the whole window, JPEG, PNG or WebP, in the themes folder next to the file. The Spotify theme becomes clear glass over it. Only for oneself: a shared color theme may not have it. |
| `--accent` | color | The current song, switches, sliders, whatever is on. |
| `--text` | color | Titles and names. |
| `--muted` | color | Second lines: artists, notes. |
| `--faint` | color | The least important text. |
| `--ink` | color | Words on a chip filled with `--text`, so nearly the background. |
| `--surface-bg` | color or `linear-gradient(a, b)` | Cards and lines on the glass. The panels of Spotify. Best half transparent. |
| `--surface-border` | color | The edge of cards. |
| `--surface-opacity` | 0 to 1 | Opacity of both. |
| `--button-bg` | color or `linear-gradient(a, b)` | Buttons. Without it the buttons of Liquid Glass stay real glass, which looks best. |
| `--button-bg-bottom` | color | The lower end of that. |
| `--button-hover-bg` | color | A button under the pointer, together with `--button-bg`. |
| `--button-color` | color | Words on buttons. |
| `--button-border` | color | The edge of buttons, together with `--button-bg`. |
| `--button-opacity` | 0 to 1 | Opacity of buttons. |
| `--button-active-bg` | color or `linear-gradient(a, b)` | The main button of a page or dialog. |
| `--button-active-color` | color | Words on it. |
| `--tag-bg` | color | The moods above the liked songs, Spotify. |
| `--play-bg` | color or `linear-gradient(a, b)` | The round play button. |
| `--play-color` | color | The sign on it. |
| `--icon-color` | color | Icons, `--muted` otherwise. |
| `--icon-hover-bg` | color | The circle behind an icon under the pointer. |
| `--glass-tint` | 0 to 1 | From clear to milky glass, 0.22 is usual. `--glass-opacity` is an older name for it. |

Other names are fine when `var()` uses them, such as `--pink: #ff7ab8; --accent: var(--pink);`.

### Rules

A test checks these, and a file that breaks one cannot join the gallery:

1. The background is dark. Lines and lights are drawn in white over it, so a light one does not work.
   Apple Music has a light side, which is only seen without a color theme.
2. `--text` has a contrast of at least 4.5:1 against the background, the panels and the cards.
3. `--muted`, `--accent`, `--icon-color`, `--button-color` and the pairs `--button-active-color` on
   `--button-active-bg` and `--play-color` on `--play-bg` have at least 3:1.
4. Nothing in the file is without effect, and it has no `@base` and no corners, sizes, gaps or blur.
5. The file is not larger than 16 KB.

And some advice:

- Take three or four colors that belong together: a dark one, one a little lighter for the cards, a
  bright one for `--accent`, and maybe a second bright one for `--play-bg`.
- Give `--muted` and `--faint` a touch of the color of the background instead of plain grey.
- Keep `--bg-bottom` darker than `--bg-top`, and `--bg-glow` below 0.35.
- Leave `--wallpaper-opacity` out, or keep it at 0.1 or less. Covers have any color, and more of them
  hides the colors of the theme.
- Set `--bg-top`, `--bg-bottom`, `--accent`, `--text`, `--muted`, `--ink`, `--surface-bg`,
  `--button-active-bg`, `--button-active-color`, `--play-bg` and `--play-color`. That is enough.

### Propose it

Ask them before you publish anything in their name. Then open **one pull request with one file**:

```sh
gh repo fork Davidonchik/rustify --clone
cd rustify
git switch -c color-theme/neon-rain
cp /path/to/themes/neon-rain.css themes/
git add themes/neon-rain.css
git commit -m "Color theme: Neon Rain"
git push -u origin color-theme/neon-rain
gh pr create --repo Davidonchik/rustify --title "Color theme: Neon Rain" --body-file description.md
```

- **Title**: `Color theme: Neon Rain`. For a change to one that is there already, with the new version:
  `Color theme: Neon Rain 1.1.0`.
- **Description**: two to four plain sentences. What it is about, where its colors come from, with a link
  if it is a palette of somebody else, and that an assistant wrote it, if one did. For a change, what is
  different and why.
- Nothing else belongs into the pull request: no pictures and no changes to the app.
- With Rust installed, `cargo test -p rustify themes` runs the same checks as GitHub.

Give them the link to the pull request. If a check fails there, its message names the line that is wrong:
correct the file and push again. Once it is merged, it is in the gallery within about half an hour.
