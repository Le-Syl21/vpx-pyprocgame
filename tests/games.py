#!/usr/bin/env python3
"""games.py PLUGIN [NAME...] : downloads the published games and plays each one a minute on a simulated table.

PLUGIN is the folder made by package.py. No Visual Pinball here: it checks that the games load and play on this system.
Fails if a game does not start, stops by itself, or raises an error."""
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
# Name: repository, and what must be added to it (repository, folder in it, folder in the game).
# Not here: Cactus Canyon Continued, that cannot start without its pictures (400 MB on the site of its author)
GAMES = {
    'judge-dredd': ('preble/JD-pyprocgame',),
    'jd2': ('clempo2/JD2-pyprocgame',),
    'judge-dredd-skeletongame': ('clempo2/JD2-SkeletonGame', 'clempo2/SkeletonGameDMD', 'procgame', 'procgame'),
    'f-14': ('Snux/F14-P-ROC',),
    'whirlwind': ('mypinballs/whirlwind', 'mypinballs/scoredisplay', '.', 'scoredisplay'),
    'earthshaker': ('scottdanesi/earthshaker-aftershock',),
    'grand-lizard': ('kneissl/GrandLizard',),
    'creature': ('preble/creature',),
    't2': ('mjocean/T2Game',),
    'skeletonproc': ('horseyhorsey/SkeletonGameVisualPinball10',),
}


def clone(repository, to):
    subprocess.run(['git', 'clone', '-q', '--depth', '1', 'https://github.com/%s.git' % repository, to], check=True)


def main():
    plugin = os.path.abspath(sys.argv[1])
    subprocess.run(['cargo', 'build', '-q', '--release', '-p', 'pyprocgame-game', '--bin', 'simulate'], cwd=os.path.join(HERE, '..'), check=True)
    program = os.path.join(HERE, '..', 'target', 'release', 'simulate' + ('.exe' if sys.platform == 'win32' else ''))
    env = dict(os.environ, PATH=plugin + os.pathsep + os.environ['PATH'])
    env.pop('PYTHONHOME', None)
    for name in ('LD_LIBRARY_PATH', 'DYLD_LIBRARY_PATH'):
        env[name] = os.path.join(plugin, 'python', 'lib')
    failed = []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as work:
        for name in sys.argv[2:] or GAMES:
            folder = os.path.join(work, name)
            clone(GAMES[name][0], folder)
            if len(GAMES[name]) > 1:
                _, repository, inside, to = GAMES[name]
                clone(repository, folder + '-more')
                shutil.copytree(os.path.join(folder + '-more', inside), os.path.join(folder, to), dirs_exist_ok=True)
            assets = os.path.join(folder, 'assets', 'assets.zip')
            if os.path.exists(assets):
                shutil.unpack_archive(assets, os.path.dirname(assets))
            try:
                r = subprocess.run([program, folder, plugin, '60'], env=env, capture_output=True, timeout=600)
                text, code = (r.stdout + r.stderr).decode('utf-8', 'replace'), r.returncode
            except subprocess.TimeoutExpired as e:
                text, code = ((e.stdout or b'') + (e.stderr or b'')).decode('utf-8', 'replace'), 'too long'
            end = re.findall(r'^ended .*$', text, re.M)
            errors = len(re.findall(r'^Traceback', text, re.M))
            ok = 'The game is ready' in text and end and end[0].startswith('ended true') and not errors and code == 0
            print('ok  ' if ok else 'FAIL', name, '| errors: %d | %s' % (errors, end[0][:160] if end else 'code %s' % code), flush=True)
            if not ok:
                failed.append(name)
                print('\n'.join(line[:200] for line in text.splitlines() if not re.search(r'INFO|DEBUG|does not exist', line))[-3000:])
    sys.exit(bool(failed))


main()
