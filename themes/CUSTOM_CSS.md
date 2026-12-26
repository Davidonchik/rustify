# How to change the look of Rustify for one person

This guide is for an AI assistant that somebody asked to change how Rustify looks for them: another accent
color, darker panels, rounder corners, larger covers, less blur. It is CSS, it stays on their computer, and
nobody else gets it. No pull request.

If others should have it too, this is the wrong guide. A theme for everyone is written in Rust, and the only
CSS that is shared is a color theme, a file with nothing but colors. For both, ask them to press **Copy guide
for an AI** under **Suggest a theme** instead.

## Where it goes

- **`custom.css`** lies over every theme. Use it for a few lines, and for what should always be so.
- **A version of their own** is a file in the themes folder. It changes Spotify or Liquid Glass and is
  switched on and off on the **Themes** page, so they can have several. **Customize this theme** makes one
  from the theme in use.

If they do not say, take `custom.css`.

## What to do

1. Ask what should look different, unless they have said it already. One question is enough.
2. Write only what changes, a few lines. What the file does not name stays as it is.
3. Keep what is already in the file.
4. Save it. If you cannot write files, answer with the whole file in one code block and say where it
   goes. The app follows every save at once. For `custom.css`, **Custom CSS** has to be on, on the
   **Themes** page under **Only for you**.
5. Ask whether it looks right, and change it until it does.

Answer in the language they write in. You need no password, no token and no other file.

## What `custom.css` can hold

Variables in `:root`, listed below, or these selectors, which do the same:

```css
:root { --accent: #ff7ab8; }
body { background: linear-gradient(#1b1830, #0c0b16); color: #f5eefc; }
.wallpaper { opacity: 0.5; }
button { background-color: #2a2540; color: #f5eefc; border-color: transparent; opacity: 1; }
button:hover { background-color: #3a3355; }
button.primary { background-color: #ff7ab8; color: #160f22; }
.surface { background-color: rgba(120, 100, 180, 0.22); border-color: transparent; }
.glass { opacity: 0.22; backdrop-filter: blur(28px); }
```

Rustify is not a web page. There is no layout, no font, no picture, no `url()` and no other selector:
whatever is not named here has no effect. Text should stay easy to read on what lies behind it, at
least 4.5:1, and the background dark, because lines and lights are drawn in white over it.

## What a version of their own looks like

```css
/**
 * @name Night Drive
 * @author me
 * @description One sentence about it.
 * @version 1.0.0
 * @base glass
 * @colors tokyo-night
 */
:root {
  --radius: 14px;
  --button-radius: 10px;
  --cover-radius: 4px;
  --gap: 8px;
  --cover-size: 180px;
  --glass-tint: 0.34;
}
```

- `@base` is the theme it changes: `glass` for Liquid Glass or `spotify` for Spotify.
- `@colors` is the file name of a color theme it comes with, without `.css`. Colors can also be written
  into the file itself, or left out, and then the usual ones stay. **Default** under **Color themes** stands
  for these colors, and another color theme takes their place.
- The file has the name in small letters with hyphens, here `night-drive.css`.

The sliders under **Settings > Glass** lie over it. If they were moved, press **Default** there before you
judge it.

## Corners, sizes and glass

Sizes are in `px`. A value beyond the two ends is cut.

| Variable | Value | What it changes | Liquid Glass | Spotify |
| --- | --- | --- | --- | --- |
| `--radius` | 0 to 42 | Corners of the panels. Spotify goes up to 24. | 20 | 8 |
| `--button-radius` | 0 to 24 | Corners of buttons and chips. 24 is fully round. The play button is always a circle. | 24 | 24 |
| `--cover-radius` | 0 to 40 | Corners of a cover in a row of covers. Others follow by their size. | 12 | 6 |
| `--gap` | 4 to 28 | Space around and between the panels. | 12 | 8 |
| `--library-width` | 240 to 420 | Width of the library until the listener drags its edge. | 304 | 320 |
| `--row-height` | 38 to 72 | Height of a song in a list. | 48 | 50 |
| `--cover-size` | 110 to 260 | Width of a cover in a row of covers. | 155 | 155 |
| `--cover-space` | 8 to 40 | Space between those covers. | 18 | 20 |
| `--blur` | pixels | Blur behind the glass. | 28 | none |
| `--refraction` | 0 to 2, without `px` | How much the edges of the glass bend what is behind them. | 1 | none |
| `--edge-light` | 0 to 2, without `px` | How bright the edges of the glass shine. | 1 | none |

One idea that shows in several places looks best: sharp corners on the panels, the buttons and the covers,
and a large `--gap` with a large `--radius`.
