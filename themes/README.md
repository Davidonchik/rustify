# Themes

| | What it is | Who gets it |
| --- | --- | --- |
| **A theme** | A whole look, like Spotify and Liquid Glass. Written in Rust, a part of the app | Everyone, with the next version of Rustify |
| **A color theme** | One CSS file in this folder that only names colors. Goes with every theme | Everyone, in the gallery of the app |
| **A change for yourself** | CSS that changes the corners, sizes, glass or colors of a theme | Only you |

CSS does not make a theme. A file that gives Liquid Glass other corners and colors stays with you, and a pull
request with one is not merged. Its colors alone can become a color theme.

## Suggest a theme

A theme decides where things are, how they are drawn and how they move. It is a pull request with Rust code,
and [AGENTS.md](AGENTS.md#part-one-a-theme) says where it goes and what it has to do. It is a lot of work, so
show the idea in an [issue](https://github.com/Davidonchik/rustify/issues) first.

[`spotify.css`](spotify.css) and [`liquid-glass.css`](liquid-glass.css) are not the themes themselves. They
say who made them and what their sizes are, for the gallery and for copies.

## Suggest a color theme

**With an AI assistant.** Open **Themes** in Rustify, press **Copy guide for an AI** under **Suggest a
theme**, and paste it into the assistant you use. It asks what you would like, writes the file, tries it
with you and opens the pull request. The guide is [AGENTS.md](AGENTS.md), and an assistant that can read
links only needs its address.

**By hand.**

1. Press **New color theme**. A copy of the colors you have now opens in the app, which changes with every
   save. [AGENTS.md](AGENTS.md#all-colors) lists all of them.
2. Put your user name on GitHub after `@author`. It is shown under the color theme, with your picture.
3. Press **Suggest for everyone** on its page. GitHub opens with the file filled in, and it is on your
   clipboard too, in case the page comes up empty. Press **Commit changes**, and GitHub guides you to a pull
   request. You can also add `themes/<name>.css` in a pull request yourself, with the title
   `Color theme: <name>`.

The **Test** workflow checks that the file is complete, easy to read and has no line without effect. Once the
pull request is merged, the color theme is in the gallery of everybody, without a new version of the app.

To change yours later, raise its `@version` in the same way. People who have it see an update.

## Only for yourself

**Only for you** on the same page has two ways, and [CUSTOM_CSS.md](CUSTOM_CSS.md) is the guide for both:

- **Customize this theme** makes a version of your own of the theme in use, which you can switch on and off.
- **Custom CSS** lies over every theme. A color or two that should always be so belong there.

## How it works

The app reads one file, `themes.json` on the `theme-gallery` branch, and loads the pictures next to it. The
**Themes** workflow builds both from this folder: it starts Rustify with an invented library, puts on one
theme after the other and takes pictures of a playlist, Home, an artist and the lyrics. The dates come from
the history of the file.

A CSS file only holds numbers and colors: the app reads the variables it knows and nothing else, so it cannot
run code, load pictures or reach the network.
