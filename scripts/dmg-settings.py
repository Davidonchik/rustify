# The window of the disk image, read by dmgbuild. The picture is assets/macos/dmg.png, twice as large in dmg@2x.png.
files = [defines["app"]]  # noqa: F821
symlinks = {"Applications": "/Applications"}
icon = defines["assets"] + "/rustify.icns"  # noqa: F821
background = defines["assets"] + "/macos/dmg.png"  # noqa: F821
window_rect = ((200, 160), (660, 440))
icon_locations = {"Rustify.app": (180, 180), "Applications": (480, 180)}
icon_size = 128
text_size = 13
format = "UDZO"
filesystem = "HFS+"
