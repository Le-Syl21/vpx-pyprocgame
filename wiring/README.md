# Wiring

Most games use the numbers of the manual of their machine, like the tables of Visual Pinball, and need nothing here.
Some authors wired their own machine differently: a file here says which wire is which.

```yaml
file: F14.py          # The file at the top of the game that tells it from the others
numbering: plain      # The table numbers its switches and lamps from 1 to 64 (System 11); "matrix" for 11, 12... 88
relay: C06            # The coil that switches between coils 1-8 and 25-32 on a System 11
coils:                # Number in the table: name in the machine file of the game
  1: C09
switches: {}          # The same for switches
lamps: {}             # and lamps
```

A `vpx.yaml` file in the folder of a game does the same, without `file`.
