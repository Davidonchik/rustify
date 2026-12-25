# How to write a theme for Rustify

These are the complete rules for a Rustify theme, for people and for AI assistants. This text comes
with the app and a test compares it with what the app reads, so it always fits the version it was
copied from. Whatever is not named here has no effect.

## What a theme is

One CSS file with a comment in front and variables in `:root`. It only holds colors and a few
numbers. Rustify does not draw a web page: there are no elements to select, no layout, no fonts, no
images, no `url()`, no `@import`, no scripts.

The same file colors both versions of the interface:

- **Liquid Glass**: panels of glass float over the background. The blurred cover of the current song
  lies on the background when the theme lets it through.
- **Spotify**: flat panels with gaps between them. The gaps have the color of `--bg-top`, and the
  panels that of `--surface-bg` over it.

## The file

```css
/**
 * @name Night Drive
 * @author your name
 * @description One short sentence about it.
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

The name has up to 32 letters, the author 40, the description 120. The file name is the name in
small letters with hyphens: `night-drive.css`.

## All variables

Colors are `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()` or `hsla()`. Every variable may
be left out, and then the look of the version stays.

| Variable | Value | What it colors |
| --- | --- | --- |
| `--bg-top` | color | Top of the window. The gaps between panels in the Spotify version. |
| `--bg-bottom` | color | Bottom of the window, Liquid Glass. |
| `--bg-color` | color or `linear-gradient(a, b)` | Both of them at once. |
| `--bg-glow` | color | A soft light at the top right, Liquid Glass. |
| `--wallpaper-opacity` | 0 to 1 | How much of the blurred cover is seen, Liquid Glass. A background of the theme hides it unless this is set. |
| `--bg-overlay-opacity` | 0 to 1 | How much that cover is darkened, 1 is usual. |
| `--accent` | color | The current song, switches, sliders, whatever is on. |
| `--text` | color | Titles and names. |
| `--muted` | color | Second lines: artists, notes. |
| `--faint` | color | The least important text. |
| `--ink` | color | Words on a chip filled with `--text`, so nearly the background. |
| `--surface-bg` | color or `linear-gradient(a, b)` | Cards and lines on the glass. The panels of the Spotify version. Best half transparent. |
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
| `--play-bg` | color or `linear-gradient(a, b)` | The round play button. |
| `--play-color` | color | The sign on it. |
| `--icon-color` | color | Icons, `--muted` otherwise. |
| `--icon-hover-bg` | color | The circle behind an icon under the pointer. |
| `--glass-tint` | 0 to 1 | From clear to milky glass, 0.22 is usual. `--glass-opacity` is an older name for it. |
| `--blur` | pixels | Blur of the glass, `28px` is usual. |

Other names are fine when `var()` uses them, such as `--pink: #ff7ab8; --accent: var(--pink);`.

## Rules for a good theme

Rustify checks these, and a theme that breaks one cannot join the gallery:

1. The background is dark. Lines and lights are drawn in white over it, so a light theme does not
   work.
2. `--text` has a contrast of at least 4.5:1 against the background, the panels and the cards.
3. `--muted`, `--accent`, `--icon-color`, `--button-color` and the pairs `--button-active-color` on
   `--button-active-bg` and `--play-color` on `--play-bg` have at least 3:1.
4. Nothing in the file is without effect.
5. The file is not larger than 16 KB.

And some advice:

- Take three or four colors that belong together: a dark one, one a little lighter for the cards, a
  bright one for `--accent`, and maybe a second bright one for `--play-bg`.
- Give `--muted` and `--faint` a touch of the color of the background instead of plain grey.
- Keep `--bg-bottom` darker than `--bg-top`, and `--bg-glow` below 0.35.
- Leave `--wallpaper-opacity` out, or keep it at 0.1 or less. Covers have any color, and more of them
  hides the colors of the theme.
- Set `--bg-top`, `--bg-bottom`, `--accent`, `--text`, `--muted`, `--ink`, `--surface-bg`,
  `--button-active-bg`, `--button-active-color`, `--play-bg` and `--play-color`. That is enough for a
  whole theme.

## Trying it

Save the file in the themes folder of Rustify. **Themes > Open folder** in the app opens it. The theme
appears on the page at once, and every time the file is saved the app changes its colors. Lines that
have no effect, and colors that are hard to read, are listed on the same page.

An assistant that cannot write files answers with the whole file in one code block.
