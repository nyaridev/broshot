# Manual check

What `scripts/check.py` and `scripts/smoke.py` can't cover: the real screen, the real keyboard, other programs, and the
installer. Run it before a release, and after a change to the part it covers. `start-dev.bat sample` is enough for most.

## Capture

- [ ] The hotkey for an area freezes the screen at once, in front of everything, and arrow keys and Escape work without a
      click first. Three times in a row, too.
- [ ] The selection reaches every monitor, also with different scaling on each. The magnifier and the size are right on
      both, and a selection across two monitors has no seam.
- [ ] The screen dims softly as the selection opens and comes back softly after Escape and after a screenshot, without a
      flash. Meanwhile a click or a letter already goes to the app under it. With animations off in Windows it's at once.
- [ ] While a game engine or a render has the PC busy, the magnifier stays with the pointer, also with a quick mouse.
- [ ] "Window" follows the window under the pointer, and leaves out its shadow.
- [ ] A window half behind another one is taken whole, without the other one. With a menu of its own open, that's on it.
- [ ] The full screen is the one with the pointer. The last area is the same area again.
- [ ] With "Show the mouse pointer" the pointer is there, at the right place and size.
- [ ] After a delay of 5 seconds an open menu is on the picture.
- [ ] From the Capture page the window isn't on the picture and stays where it is. With a delay it goes, and comes back.
- [ ] After every kind of screenshot the card is there at once, also several times in a row.
- [ ] **HDR on:** colors are as on the screen, not washed out.
- [ ] **A game in full screen,** exclusive and borderless: the picture isn't black. Note what the game does when the
      selection opens.
- [ ] The next screenshot doesn't have Broshot's own card on it.

## Hotkeys

- [ ] With Greenshot running, Broshot says Print Screen is taken, and "Use free keys" gives keys that work. Greenshot still
      works.
- [ ] Settings hears Print Screen, alone and with Ctrl, Alt and Shift, and nothing else reacts to it meanwhile. Windows
      only tells that it was let go, so the tests make that up. Both hotkeys of a capture that has two work.
- [ ] While a hotkey waits, Tab and Enter reach "Clear" and "Add another". Enter held down on a hotkey opens it once.

## After a screenshot

- [ ] The picture pastes into a chat, a browser, Paint and Word. The text pastes into Notepad.
- [ ] The card shows at the bottom right of the monitor with the pointer, takes no focus from what's typed in, stays under
      the pointer, and each of its buttons works.
- [ ] With "Ask each time" a menu opens at the pointer. A click elsewhere saves in the place that was picked last.
- [ ] A place on a USB drive that's out: the screenshot is in the safe folder and the card says why.

## The window

- [ ] It spreads out from its middle as it opens and draws back as it closes or minimizes. Pages and the
      sections of Settings fade; nothing slides in. With animations off in Windows, things only fade.
- [ ] Every edge and corner resizes it smoothly, over a full library too. The header drags, snaps and maximizes it.
- [ ] A right click on the header, a screenshot, a field and selected text each opens the app's own menu.
- [ ] Text on a picture can be selected with the mouse and copied, and the marked letters are the ones under it.
- [ ] A new screenshot opened at once shows its text as Mirage reads it, line by line where it stands, and nothing jumps.
- [ ] The editor draws where the mouse is, also with the window on a monitor with another scale.
- [ ] In the editor, a line drawn quickly by hand is smooth, and Shift makes a circle round.
- [ ] Delete puts the file in Windows' trash.
- [ ] Theme: System follows Windows when its color mode changes. No flash of the other theme at start.

## Tray and taskbar

- [ ] The tray icon and the taskbar icon are sharp on a light and a dark taskbar.
- [ ] A click on the tray icon opens the window, a right click the menu, and each row works. No menu is on a screenshot
      taken from it.
- [ ] A right click on the taskbar button offers the screenshots, the library, Settings and Quit.

## Installer and updates

Updates need a key and a published release (`AGENTS.md`, Releasing).

- [ ] It installs without asking for an administrator. "Start Broshot with Windows" is ticked on a new PC. After signing in
      again with it on, Broshot is in the tray without a window and its hotkeys work.
- [ ] Without the internet, the first screenshot is read.
- [ ] Uninstalled from Windows' settings, the app is gone, and settings and screenshots stay.
- [ ] A newer release is offered. "Update and restart" installs it and opens it by itself.
