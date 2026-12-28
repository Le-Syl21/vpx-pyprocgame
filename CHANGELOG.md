# Changes

## 0.2.0

**Each game now runs in its own program, locked by the system.** Until 0.1.0 the Python of a game had all the rights of Visual Pinball, thus yours.

- A game reads its own folder only. No network, no other program. Windows: AppContainer; Linux: Landlock and seccomp; macOS: its sandbox.
- A game writes no file by itself: it asks the plugin, that writes only files of data, in the folder of the game.
- Its data goes to the disk like a log: 1 MB per minute after the first 4 MB, 256 MB and 100 new files at most.
- At most 256 MB of memory and, on Windows and Linux, half of the processors, always after the table.
- A game that crashes or that hangs no longer takes Visual Pinball with it.
- What a game says goes to its own log, written by the plugin.
- The log says what was refused.

Thanks to superhac for raising the question.

## 0.1.0

First version.

- Plays the games written with pyprocgame and SkeletonGame (P-ROC) in Visual Pinball X 10.9, on Windows, Linux and macOS, without anything else to install.
- Takes the place of PinMAME for a table that has a `pyprocgame` folder next to it: no script to change.
- Games in Python 2 or Python 3, recognised file by file. The Python 3 version of each game is left for the modders.
- Display (128x32, HD), segments, sound, lamps, flippers, motors, backglass and DOF.
- Snake Byte: an example table with its rules in Python 3.
- A page in the menu of Visual Pinball (F12), with the games to download, the films and Discord.
- The files for Windows and macOS are signed.

Films: https://le-syl21.github.io/vpx-pyprocgame/. What to download for each game: https://github.com/Le-Syl21/vpx-pyprocgame/blob/main/docs/GAMES.md
