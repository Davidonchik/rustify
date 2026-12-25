# Themes

Every `.css` file in this folder is in the gallery of the app, on its **Themes** page. There people try
them with one click, and remove them the same way.

## Make one

1. Open **Themes** in Rustify and press **New theme**. A copy of the colors you have now opens in your
   editor, and the app changes with every save.
2. Or press **Copy guide for an AI**, paste it into the assistant you use, and say what you would like:
   "a theme like a rainy evening in Lisbon". Save the answer as a `.css` file in the folder that
   **Open folder** shows, or drop it on the window.

[AGENTS.md](AGENTS.md) lists everything a theme can change.

## Share it

Press the share button on the card of your theme. GitHub opens with the file filled in, and the theme
is on your clipboard too, in case the page comes up empty. Put your name after `@author`, press
**Commit changes**, and GitHub guides you to a pull request. You can also add `themes/<name>.css` in a
pull request yourself.

The **Test** workflow checks that the file is complete, readable and has no line without effect. Once
the pull request is merged, the theme is in the gallery of everybody within minutes, without a new
version of the app.

To change your theme later, raise its `@version` in the same way. People who have it see an update.

## How it works

The app reads one file, `themes.json` on the `theme-gallery` branch, which the **Themes** workflow
builds from this folder. A theme only holds colors: the app reads the variables it knows and nothing
else, so a theme cannot run code, load pictures or reach the network.
