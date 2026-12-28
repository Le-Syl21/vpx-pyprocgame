<img src=".github/flags/gb.svg" height="16" alt=""> English · <a href="README.fr.md"><img src=".github/flags/fr.svg" height="16" alt=""> Français</a>

# P-ROC games for Visual Pinball X

[![Discord](https://img.shields.io/badge/Discord-help%20%26%20questions-5865F2?logo=discord&logoColor=white)](https://discord.gg/tjYBHHgaWV)

Since 2009, owners of real pinball machines have been replacing their electronics with a [P-ROC board](https://www.multimorphic.com/) and rewriting the rules of the game on a computer, in Python. Some of these games are famous: Cactus Canyon Continued finishes the machine that Bally left unfinished, Judge Dredd got new rules and a wizard mode.

This plugin plays them in Visual Pinball X 10.9, **in the tables you already have, without changing their script**, on Windows, Linux and macOS.

[![Cactus Canyon Continued in Visual Pinball](docs/cactus-canyon-continued.webp)](https://le-syl21.github.io/vpx-pyprocgame/#cactus-canyon-continued)

*Cactus Canyon Continued, played by the plugin. Click for the film with the sound.*

## Why

These games could be played in Visual Pinball until now, but only on Windows, with Python 2.7, a dozen old installers in the right order, and tables with a modified script. Python 2 has been dead since 2020 and the installers no longer work on a recent Windows: most people gave up.

Here there is one folder to copy. The plugin contains its own Python 3.15, and translates the Python 2 of the games while they load. The games stay as their authors wrote them.

## Install

1. Visual Pinball X **10.9** is required.
2. Download the file for your system from the [releases](https://github.com/Le-Syl21/vpx-pyprocgame/releases) and unpack it. It gives a folder `pyprocgame`.
3. Put this folder in the `plugins` folder of your Visual Pinball preferences:

   | System | Folder |
   |---|---|
   | Windows | `%AppData%\VPinballX\10.9\plugins` |
   | Linux | `~/.local/share/VPinballX/10.9/plugins` |
   | macOS | `~/Library/Application Support/VPinballX/10.9/plugins` |

4. Start any table, press **F12** → **Plugins** → **P-ROC games**, tick **Enable**, then quit and start the table again.

No Python to install, no driver, no registry.

## Is it safe?

A game is a program, written by somebody you may not know. So it does not run inside Visual Pinball: each game has its own small program, that your system locks up before the first line of the game is read.

| A game can | A game cannot, and the log says when it tried |
|---|---|
| read its own folder and the plugin | read your documents, or anything else |
| have the plugin save its settings, scores and texts in its folder | write a file by itself, change its own program, or leave a program or a script |
| draw, play sounds, move the coils of the table | use the network: nothing is sent, nothing is downloaded |
| take 256 MB of memory, write 1 MB per minute and, on Windows and Linux, half of the processors, always after the table | start another program, or stay when you quit the table |

The lock is the one of the system: AppContainer on Windows, Landlock and seccomp on Linux (kernel 5.13 or later), the sandbox of macOS. A game opens no file to write, not even in its own folder: it asks the plugin, that checks the folder, the name and the size, and writes only files of data, from a short list. Python has a second lock, that explains what was refused. The log of Visual Pinball says if the game is isolated; if your system is too old for that, it says so too: then play only the games you trust.

Before each release, a bad game tries on each system to steal a file, to run a command, to download, and to fill the memory, the disk or the display: see [`tests/bad-game`](tests/bad-game). No lock is perfect: if you find a way out, please [open an issue](https://github.com/Le-Syl21/vpx-pyprocgame/issues).

## Add a game to a table

Put the files of the game in a folder named `pyprocgame`, next to the table:

```
Judge Dredd (Bally 1993)/
├── Judge Dredd (Bally 1993).vpx
└── pyprocgame/
    ├── jd2.py
    ├── config/
    └── ...
```

That's all. The next time the table starts, the plugin takes the place of PinMAME for this table only: the rules, the display and the sound come from the P-ROC game; the lamps, the flippers, the backglass (B2S) and the DOF effects follow. To go back to the original game, rename the folder.

**No score in desktop mode?** Some tables have a frame for the digits of the original machine, and the P-ROC game draws on a dot display instead. Press **F12** → **Display Settings** → **ScoreView Display**, choose **Embedded in playfield**, and put it where you like.

If a folder holds several tables, use `pyprocgame/<name of the table file>/` for each.

## The games

| | |
|---|---|
| [![JD2 (Judge Dredd)](docs/jd2.webp)](https://le-syl21.github.io/vpx-pyprocgame/#jd2) | [![F-14 2.0](docs/f-14-tomcat-2.webp)](https://le-syl21.github.io/vpx-pyprocgame/#f-14-tomcat-2) |
| [JD2 (Judge Dredd)](https://le-syl21.github.io/vpx-pyprocgame/#jd2) | [F-14 2.0](https://le-syl21.github.io/vpx-pyprocgame/#f-14-tomcat-2) |
| [![Whirlwind V2](docs/whirlwind-v2.webp)](https://le-syl21.github.io/vpx-pyprocgame/#whirlwind-v2) | [![Earthshaker Aftershock](docs/earthshaker-aftershock.webp)](https://le-syl21.github.io/vpx-pyprocgame/#earthshaker-aftershock) |
| [Whirlwind V2](https://le-syl21.github.io/vpx-pyprocgame/#whirlwind-v2) | [Earthshaker Aftershock](https://le-syl21.github.io/vpx-pyprocgame/#earthshaker-aftershock) |

Each game has its film: [**watch them all here**](https://le-syl21.github.io/vpx-pyprocgame/). They are recorded live in Visual Pinball on a Mac, with all the sounds: the ball, the flippers, and the music of the game when its author published it. A small program plays, not very well.

The games are not included: they belong to their authors, who publish them freely. Download them from the links; [this page](docs/GAMES.md) tells what to take for each one. The tables are the usual ones, from the usual sites.

| Game | By | Table | State | Sound of the game | Film |
|---|---|---|---|---|---|
| [Cactus Canyon Continued](https://github.com/CarnyPriest/CCCforVP) | Eric Priepke, Visual Pinball version by CarnyPriest | Cactus Canyon (Bally 1998) | plays | complete | [▶](https://le-syl21.github.io/vpx-pyprocgame/#cactus-canyon-continued) |
| [JD2 (Judge Dredd)](https://github.com/clempo2/JD2-pyprocgame) | Clement Pellerin (clempo2), on the game of Gerry Stellenberg and Adam Preble | Judge Dredd (Bally 1993) | plays | complete | [▶](https://le-syl21.github.io/vpx-pyprocgame/#jd2) |
| [the same with SkeletonGame](https://github.com/clempo2/JD2-SkeletonGame) | Clement Pellerin (clempo2) | Judge Dredd (Bally 1993) | plays | complete |  |
| [Judge Dredd](https://github.com/preble/JD-pyprocgame) | Gerry Stellenberg, Adam Preble | Judge Dredd (Bally 1993) | plays | complete | [▶](https://le-syl21.github.io/vpx-pyprocgame/#judge-dredd) |
| [F-14 2.0](https://github.com/Snux/F14-P-ROC) | Mark Sunnucks | F-14 Tomcat (Williams 1987) | plays | music, voices and effects; 4 effects not published | [▶](https://le-syl21.github.io/vpx-pyprocgame/#f-14-tomcat-2) |
| [Whirlwind V2](https://github.com/mypinballs/whirlwind) | Jim Askey (myPinballs) | Whirlwind (Williams 1990) | plays | not published | [▶](https://le-syl21.github.io/vpx-pyprocgame/#whirlwind-v2) |
| [Earthshaker Aftershock](https://github.com/scottdanesi/earthshaker-aftershock) | Scott Danesi | Earthshaker (Williams 1989) | plays | not published | [▶](https://le-syl21.github.io/vpx-pyprocgame/#earthshaker-aftershock) |
| [Grand Lizard](https://github.com/kneissl/GrandLizard) | kneissl | Grand Lizard (Williams 1986) | plays | music and effects; 1 effect not published | [▶](https://le-syl21.github.io/vpx-pyprocgame/#grand-lizard) |
| [Creature](https://github.com/preble/creature) | Adam Preble | Creature from the Black Lagoon (Bally 1992) | plays; a first draft, with few rules | not published | [▶](https://le-syl21.github.io/vpx-pyprocgame/#creature) |
| [T2 (SkeletonGame example)](https://github.com/mjocean/T2Game) | Michael Ocean | Terminator 2 (Williams 1991) | plays; an example, pictures not published either | not published | [▶](https://le-syl21.github.io/vpx-pyprocgame/#terminator-2) |
| [SkeletonProc](https://github.com/horseyhorsey/SkeletonGameVisualPinball10) | horseyhorsey | its own, supplied with it | plays; an example | music and effects; 4 not published | [▶](https://le-syl21.github.io/vpx-pyprocgame/#skeletonproc) |

Not playable for now: Iron Man HD, Pin-Bot, The Addams Family, F-14 Second Sortie and the two Indiana Jones. Their published version is incomplete (whole modules or a private version of the library are missing). If you are the author of one of them, [write to us](https://github.com/Le-Syl21/vpx-pyprocgame/issues): the rest is ready.

"Not published" means that the author did not put these files online, most often because they did not have the rights. The plugin replaces them (silence, a black picture, the closest font) and the game goes on. The log of Visual Pinball gives their names. The noises of the table (ball, flippers, bumpers) are always there: they come from Visual Pinball.

## Write or change a game

You can write your rules **directly in Python 3**. The plugin looks at each file and recognises its version by itself: a Python 2 game can be modified with Python 3 files, one by one.

**The example.** [`examples/snake-byte`](examples/snake-byte) is a small table with a complete game in less than 300 lines of commented Python 3: attract mode, three balls, ball saver, letters to spell, jackpot, bonus, up to four players. Copy it and start from there.

<a href="https://le-syl21.github.io/vpx-pyprocgame/#snake-byte"><img src="docs/snake-byte.webp" width="480" alt="Snake Byte, the example table"></a>

*Click for the film.*

**The existing games, in Python 3.** Every game that you play is also left as readable Python 3, comments included, in the preferences folder of Visual Pinball (the one that holds `plugins`):

```
pyprocgame/python3/<name of the game>/
```

Take a file from there, change it, and put it in place of the original in the `pyprocgame` folder of the table. These files start with the line `# vpx-pyprocgame: Python 3 syntax, Python 2 behaviour`: it tells the plugin that divisions, texts and so on must go on behaving as the author meant them. Keep it in the files you take from an old game; don't put it in the ones you write.

**What a game can use**: [pyprocgame](http://pyprocgame.pindev.org) and [SkeletonGame](http://mjocean.github.io/PyProcGameHD-SkeletonGame/) are in the plugin, with the standard modules of Python, PyYAML and Pillow. A game that has its own `procgame` folder uses that one.

**Paths.** Everything the game needs is in its `pyprocgame` folder, next to the table. Start from the folder of your file: `HERE = os.path.dirname(os.path.abspath(__file__))`, as in Snake Byte. Old games often ask for a path of the computer of their author (`C:\P-ROC\...`, `./games/jd/sound/...`): the plugin then looks for the same file in this folder, and changes nothing.

**Wiring.** Tables and games usually agree, because both use the numbers of the manual of the machine. When a game is wired differently, a small file tells which is which: see [`wiring`](wiring/README.md).

**When something goes wrong**, the errors of the game are in the log of Visual Pinball (`vpinball.log`), with the line of the file. Everything the game says is in its own log, `pyprocgame/logs/<name>.log` in the preferences folder: the plugin writes it, at its own pace, and ends a game that runs away. A game writes only files of data (`.yaml`, `.json`, `.txt`, `.db`...): if yours needs another kind, the log says `Refused`, tell us. Start Visual Pinball with the environment variable `PYPROCGAME_TRACE=1` to see every switch, every coil and every sound.

## How it works

| | |
|---|---|
| **Rust, the plugin** | what touches Visual Pinball: the lists of coils, lamps and displays, the motors, the start of the game and its limits. It believes nothing of what a game sends |
| **Rust, the program of the game** | the locks, and everything that must be fast: the switches and the coils, the display, the segments, mixing the sounds, and the conversion of the syntax of Python 2 |
| **Python 3** | the rules of the games, unchanged, and the parts of Python 2 that behaved differently |

The conversion was checked on every P-ROC game we could find: 31 projects, 1,642 files, 695,000 lines. All of them become valid Python 3, in less than two seconds; the structure of the code was compared with what the real Python 2.7 reads. It is also available as a program: `cargo run --release -p pyprocgame-game --bin py2to3 FOLDER OUT`.

## Build

With Rust and a [portable Python 3.15](https://github.com/astral-sh/python-build-standalone):

```
path/to/python package.py out
```

`tests/vpx.py` plays the example table in the real Visual Pinball, with a program that presses the keys.

`tests/games.py` downloads the published games and plays them on a simulated table. `tests/isolation.rs` and `tests/attacks.rs` play the bad games. Before each release, all of them run on Windows, Linux (x64 and ARM) and macOS (Apple Silicon and Intel). The games of the list were played in their tables, with their backglass, on macOS and Linux.

## Licences

The plugin is under the [GPL 3](LICENSE) or later. pyprocgame (Adam Preble, Gerry Stellenberg) and SkeletonGame (Michael Ocean) are under the MIT licence: see [`framework`](framework/README.md). The games have their own licences.

## Thanks

To Adam Preble and Gerry Stellenberg for pyprocgame and the P-ROC, to Michael Ocean for SkeletonGame and for the first bridge to Visual Pinball, to the authors of the games, to those who made the tables, and to the Visual Pinball team for the plugins.
