# How to change the look of Rustify for one person

This guide is for an AI assistant that somebody asked to change how Rustify looks for them: another accent
color, darker panels, rounder corners, larger covers, less blur. It is CSS, it lies over every theme, it stays
on their computer, and nobody else gets it. No pull request.

It is no theme. Themes are written in Rust, and the only CSS that others can have too is a color theme, a file
with nothing but colors. For both, ask them to press **Copy guide for an AI** under **Suggest a theme** instead.

Two things need no CSS: corners and sizes have sliders on the page of the theme in use, and the glass has some
under **Settings > Glass**.

## What to do

1. Ask what should look different, unless they have said it already. One question is enough.
2. Write only what changes, a few lines. What the file does not name stays as it is.
3. Keep what is already in the file.
4. Save it as `custom.css`. If you cannot write files, answer with the whole file in one code block and say
   where it goes. **Open file** on the **Themes** page, under **Only for you**, opens it. **Custom CSS** has
   to be on there, and then the app follows every save at once.
5. Ask whether it looks right, and change it until it does.

Answer in the language they write in. You need no password, no token and no other file.

## What it can hold

Variables in `:root`, listed below:

```css
:root {
  --accent: #ff7ab8;
  --radius: 14px;
  --cover-radius: 4px;
  --cover-size: 180px;
}
```

Or these selectors, which do the same:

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

The sliders under **Settings > Glass** lie over the file. If they were moved, press **Default** there before
you judge it.

## Corners, sizes and glass

The two columns on the right are what Liquid Glass and Spotify have without it. Apple Music only follows the
corners of buttons and covers (24 and 8), the size of covers (184) and the space between them (21).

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
