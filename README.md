# RustyBar

**A full taskbar on every monitor, for Windows 11.** Each one has its own apps, its own windows and, if you like,
its own look. An app opens on the monitor where you clicked it.

![Two monitors, each with its own taskbar: a plain one on the left, one with moving northern lights on the right](docs/pictures/two-monitors.jpg)

**[Download the newest version](https://github.com/BlazejZuk/RustyBar/releases/latest)** · [How to start it](#try-it) · [Guide](docs/guide.md)

- **Apps open where you click.** Rules can also tie an app to one monitor, in the middle, full size or in one half of it.
- **Every bar can do everything:** Start, tray icons, window previews, jump lists, badges, clock, calendar, volume and notifications.
- **Move a window** to the other monitor by dragging its button there.
- **A designer** with ready-made looks, a preview on your real bars, moving backgrounds and your own pictures.
- **Every setting explains itself:** a "?" beside it tells what it does.
- **Works without a mouse,** with a screen reader and in high contrast.
- **Small and private:** one program of about 3 MB, nothing to install, no ads, no account, and it never goes online.
- In English and Polish.

## How it works

Click an app on a bar and it opens on that monitor. Drag its button to the other bar and the window follows.

![The browser opens on the right monitor, then on the left one; the chat window moves over when its button is dragged](docs/pictures/open-and-move.gif)

RustyBar hides the Windows taskbar while it runs and brings it back when you close it. It does not change how Windows is set up.
A few small things it does write outside its own folder: "Start with Windows", if you switch that on; the sound output, if you pick another one on a bar;
when you open Task Manager from a bar, the place where Task Manager remembers its window, so that it opens on that monitor;
and which random design this session has, a note that Windows drops when you sign out.
If it ever crashes, a second copy of it that waits in the background brings the Windows taskbar back and starts the bars again.

## Make it yours

Start from a ready-made design and change anything: place, size, colours, clock, buttons, animations.

![The designer with a preview of the bar on top and ready-made designs below](docs/pictures/designer.png)

"Preview" shows a design on your real bars, and one more click brings the old one back.

Some of the ready-made designs, as they move:

![Eleven designs: Christmas Eve, Northern lights, Magnifying dock, Neon grid, Lava lamp, Aquarium, Winter, Rainbow edge, Campfire, Deep space and Falling code](docs/pictures/designs.webp)

<details>
<summary><b>Effects that follow the mouse</b>, a cat and a frog included</summary>

![Fourteen effects on the bar: light, comet, water, sparks, grass, dots, columns, lightning, fire, bubbles, colours, Rusty the cat, Kumek the frog, and both together](docs/pictures/follows-the-mouse.webp)

</details>

Not sure what a setting does? Point at the "?" beside it for a short answer. A click shows more, often with a small moving picture.

![The explanation of "Show desktop clears only its own monitor": in its picture one monitor is cleared and the other keeps its windows](docs/pictures/explain.png)

<details>
<summary><b>More of the settings</b>: a design for each monitor, and where apps open</summary>

![The Monitors page: every monitor can have a design of its own](docs/pictures/monitors.png)
![The Apps page: rules for the monitor and the size that apps open with](docs/pictures/apps.png)

</details>

The pictures were made on simulated monitors with stand-in apps, so letters look slightly different on a real PC.

## Try it

1. Download the zip from [the newest release](https://github.com/BlazejZuk/RustyBar/releases/latest) and unpack it to a folder where it can stay. Or [build it yourself](docs/building.md).
2. Start `RustyBar.exe`. Windows may warn about an unknown publisher, because the program is not signed: choose **More info**, then **Run anyway**.
3. Right-click an empty spot on a bar for the settings, the designer, starting with Windows, and Exit.

**To get the Windows taskbar back,** choose Exit there or press Ctrl+Alt+Shift+Q.

[The guide](docs/guide.md) explains everything it can do, and also [the known limits](docs/guide.md#known-limits).
If you used Multi-bar before, [your settings come along](#from-multi-bar-to-rustybar).

## Good to know

- It is a young project. It has been in use on a real PC with two monitors, but only for a short time; three and four monitors were tried only on simulated ones.
- Windows has no official way to replace its taskbar, so a Windows update can break parts of RustyBar.
- To do its work it notices the Windows key, Alt + Tab, clicks outside its own small windows, and which windows are open. All of that stays on your PC.
- Settings and a log are in `%APPDATA%\RustyBar`. The log has names of programs, but no window titles.
- To remove it, switch off "Start with Windows" if you used it, choose Exit, and delete its folder and `%APPDATA%\RustyBar`.

Something doesn't work? [Open an issue](../../issues) and say which version you have and how your monitors are arranged.

## For programmers

Plain Rust and the Windows API, without frameworks. [How to build and test it](docs/building.md), and [what is planned](ROADMAP.md).
GitHub builds every pull request on Windows and runs the quick tests.
RustyBar is written with [Claude](https://claude.com/claude-code); `CLAUDE.md` has its working notes, which also explain how the code is laid out.

## From Multi-bar to RustyBar

RustyBar was called Multi-bar until version 0.14, which was written in C++. Everything since then is in Rust; that version was compared
with the original part by part.

**Coming from Multi-bar?** Just start `RustyBar.exe`. It closes MultiBar if that is running and brings your settings, designs, pictures
and "Start with Windows" along. The old folder `%APPDATA%\MultiBar` stays as it was, as a way back; delete it when you no longer want it.

The old version is still there: [its download](https://github.com/BlazejZuk/RustyBar/releases/tag/v0.14) and [its code](https://github.com/BlazejZuk/RustyBar/tree/v0.14).

## Thanks

[RetroBar](https://github.com/dremin/RetroBar) and [ManagedShell](https://github.com/cairoshell/ManagedShell)
(both Apache License 2.0) worked out how Explorer places the Start menu and hands out tray icons. RustyBar follows what they found.

## Licence

[MIT](LICENSE): use it, change it and share it freely, without any guarantee. Multi-bar, the original, is © 2026 BlazejZuk.
