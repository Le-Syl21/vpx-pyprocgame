#!/usr/bin/env python3
"""vpx.py VPX PLUGIN OUT [SECONDS] : the example table played in the real Visual Pinball, by a program.

VPX is the program of Visual Pinball, PLUGIN the folder made by package.py, or - for a VPX that brings the plugin. In OUT: the log, and pictures of the screen.
The test fails if the game does not start, does not play, or if VPX does not end well."""
import os
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
INI = """[Player]
BGSet = 1
PlayfieldFullScreen = 0
PlayfieldWndX = 0
PlayfieldWndY = 200
PlayfieldWidth = 1000
PlayfieldHeight = 440
StartupWizardVersion = 1
MaxTexDimension = 1024
AAFactor = 1
{more}
[ScoreView]
ScoreViewOutput = 1
ScoreViewWndX = 0
ScoreViewWndY = 0
ScoreViewWidth = 768
ScoreViewHeight = 192
[Frontend]
SetupDone = 1
"""
ENABLE = '[Plugin.PyProcGame]\nEnable = 1\n'


def picture(name):
    try:
        if sys.platform == 'linux':
            subprocess.run(['import', '-window', 'root', name], check=True, timeout=60)
        elif sys.platform == 'darwin':
            subprocess.run(['screencapture', '-x', name], check=True, timeout=60)
        else:
            subprocess.run(['powershell', '-NoProfile', '-Command', 'Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[Windows.Forms.Screen]::PrimaryScreen.Bounds;'
                            '$i=New-Object Drawing.Bitmap $b.Width,$b.Height; [Drawing.Graphics]::FromImage($i).CopyFromScreen(0,0,0,0,$i.Size); $i.Save(\'%s\')' % name], check=True, timeout=60)
    except (OSError, subprocess.SubprocessError) as e:
        print('No picture:', e)


def main():
    vpx, plugin, out = os.path.abspath(sys.argv[1]), sys.argv[2], os.path.abspath(sys.argv[3])
    seconds = int(sys.argv[4]) if len(sys.argv) > 4 else 60
    shutil.rmtree(out, ignore_errors=True)
    prefs, table = os.path.join(out, 'prefs'), os.path.join(out, 'table')
    os.makedirs(os.path.join(prefs, 'plugins'))
    if plugin != '-':
        to = os.path.join(prefs, 'plugins', 'pyprocgame')
        if sys.platform == 'darwin':
            subprocess.run(['cp', '-Rp', plugin, to], check=True)  # With the mark of what comes from the web, if it is there
        else:
            shutil.copytree(plugin, to)
    shutil.copytree(os.path.join(HERE, '..', 'examples', 'snake-byte'), table)
    subprocess.run([sys.executable, os.path.join(HERE, 'bot.py'), os.path.join(table, 'table.vbs'), os.path.join(table, 'Snake Byte.vbs'), '0.83', str(seconds)], check=True)
    with open(os.path.join(prefs, 'VPinballX.ini'), 'w') as f:
        f.write(INI.format(more=os.environ.get('VPX_INI', '').replace('|', '\n')) + ('' if plugin == '-' else ENABLE))
    log = os.path.join(prefs, 'vpinball.log')
    start = time.time()
    with open(os.path.join(out, 'output.txt'), 'w') as f:
        p = subprocess.Popen([vpx, '-PrefPath', prefs, '-Play', os.path.join(table, 'Snake Byte.vpx')], stdout=f, stderr=subprocess.STDOUT, env=dict(os.environ, PYPROCGAME_TRACE='1'))
        shots, ready = 0, None
        while p.poll() is None and time.time() - start < 420 + 4 * seconds:
            time.sleep(1)
            if ready is None and os.path.exists(log) and 'The game is ready' in open(log, encoding='utf-8', errors='replace').read():
                ready = time.time()
                print('Ready after %d s' % (ready - start))
            if ready and time.time() - ready > 12 * (shots + 1) and shots < 8:
                shots += 1
                picture(os.path.join(out, 'picture%d.png' % shots))
        ended = p.poll()
        if ended is None:
            p.kill()
    text = open(log, encoding='utf-8', errors='replace').read() if os.path.exists(log) else ''
    ours = [line.split('] ', 2)[-1] for line in text.splitlines() if 'PyProcGame' in line or 'ERROR' in line]
    print('\n'.join(line[:200] for line in ours if not re.search(r' (switch|coil) \d+ (on|off)', line)))
    coils = [int(n) for n in re.findall(r' coil (\d+) on', text)]
    switches = [int(n) for n in re.findall(r' switch (\d+) on', text)]
    print('Coils:', {n: coils.count(n) for n in sorted(set(coils))})
    print('Switches:', {n: switches.count(n) for n in sorted(set(switches))})
    checks = {
        'the game takes the place of PinMAME': 'it takes the place of PinMAME' in text,
        'the game is ready': ready is not None,
        'it gives a ball': 1 in coils,
        'the ball touches something': any(n in switches for n in list(range(41, 47)) + [51, 52, 53, 61, 62]),
        'the flippers move': any(n in coils for n in (45, 46, 47, 48)),
        'no error in the script': 'OnScriptError' not in text,
        'VPX ends well (%s)' % ended: ended == 0,
    }
    for what, ok in checks.items():
        print('ok  ' if ok else 'FAIL', what)
    sys.exit(not all(checks.values()))


main()
