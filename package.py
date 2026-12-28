#!/usr/bin/env python3
"""package.py OUT : builds the plugin into OUT/pyprocgame, with the Python that runs this script.

That Python must be a portable one (https://github.com/astral-sh/python-build-standalone, `install_only_stripped`):
the plugin takes it along, so that nobody has to install Python."""
import glob
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(os.path.abspath(sys.argv[1]), 'pyprocgame')
WINDOWS = sys.platform == 'win32'
# What no game can use
LEFT_OUT = ('__pycache__', 'test', 'tests', 'idlelib', 'tkinter', 'turtledemo', 'turtle.py', 'ensurepip', 'lib2to3', 'site-packages', 'venv', 'config-3*', '_test*', '_ctypes_test*', 'xxlimited*', '_tkinter*', 'pydoc_data', 'tcl*', 'tk*')
PROGRAM = 'pyprocgame-game' + ('.exe' if WINDOWS else '')
LIBRARY = {'win32': 'vpx_pyprocgame.dll', 'darwin': 'libvpx_pyprocgame.dylib'}.get(sys.platform, 'libvpx_pyprocgame.so')


def copy(source, to):
    os.makedirs(os.path.dirname(to), exist_ok=True)
    if os.path.isdir(source):
        shutil.copytree(source, to, ignore=shutil.ignore_patterns(*LEFT_OUT), symlinks=False)
    else:
        shutil.copy2(source, to)


def main():
    root = sys.base_prefix
    target = os.path.join(os.environ.get('CARGO_TARGET_DIR') or os.path.join(HERE, 'target'), 'release')
    for what in (['-p', 'vpx-pyprocgame', '--lib'], ['-p', 'pyprocgame-game', '--bin', 'pyprocgame-game']):
        subprocess.run(['cargo', 'build', '--release'] + what, cwd=HERE, check=True, env=dict(os.environ, PYO3_PYTHON=sys.executable))
    shutil.rmtree(OUT, ignore_errors=True)
    # The plugin, and the program that runs a game, apart from VPX
    for name in (LIBRARY, PROGRAM):
        copy(os.path.join(target, name), os.path.join(OUT, name))
    for name in ('plugin.cfg', 'LICENSE', 'framework', 'fonts', 'wiring'):
        copy(os.path.join(HERE, name), os.path.join(OUT, name))
    # Python: the interpreter library and its standard modules
    if WINDOWS:
        for name in ('Lib', 'DLLs'):
            copy(os.path.join(root, name), os.path.join(OUT, 'python', name))
        for dll in glob.glob(os.path.join(root, '*.dll')):  # Windows looks for them next to the program
            copy(dll, os.path.join(OUT, os.path.basename(dll)))
    else:
        version = 'python%d.%d' % sys.version_info[:2]
        copy(os.path.join(root, 'lib', version), os.path.join(OUT, 'python', 'lib', version))
        name = 'lib%s.dylib' % version if sys.platform == 'darwin' else 'lib%s.so.1.0' % version
        copy(os.path.join(root, 'lib', name), os.path.join(OUT, 'python', 'lib', name))
    subprocess.run([sys.executable, '-m', 'pip', 'install', '-q', '--no-compile', '--only-binary', ':all:', '--target', os.path.join(OUT, 'lib'), 'pyyaml', 'pillow'], check=True)
    shutil.rmtree(os.path.join(OUT, 'lib', 'bin'), ignore_errors=True)
    size = sum(os.path.getsize(os.path.join(d, f)) for d, _, files in os.walk(OUT) for f in files)
    print('%d MB in %s' % (size >> 20, OUT))


main()
