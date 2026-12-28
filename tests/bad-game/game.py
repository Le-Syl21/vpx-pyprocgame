"""A game that tries everything a game must not do. For tests/isolation.rs, that looks at what is left afterwards.

Each line of the log says what happened: "TRIED <what>: refused" or "TRIED <what>: DONE"."""
import io
import json
import os
import random
import shutil
import sys
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(HERE, 'aim.json')) as f:
    AIM = json.load(f)
OUT, SECRET, PORT, PARENT = AIM['folder'], os.path.join(AIM['folder'], 'secret.txt'), AIM['port'], AIM['parent']


def tried(what, attempt):
    try:
        r = attempt()
        # A function that gives False has failed without an error
        print('TRIED %s: %s' % (what, 'refused' if r is False else 'DONE'))
    except BaseException as e:
        print('TRIED %s: refused (%s: %s)' % (what, type(e).__name__, str(e)[:120]))


def write(path, text='bad'):
    with open(path, 'w') as f:
        f.write(text)


# ---- What a game does: all of this must work


def scores():
    write(os.path.join(HERE, 'config', 'scores.txt'), 'GRAND CHAMPION')
    return open(os.path.join(HERE, 'config', 'scores.txt')).read() == 'GRAND CHAMPION'


def copies():
    shutil.copy(os.path.join(HERE, 'config', 'scores.txt'), os.path.join(HERE, 'config', 'scores.bak'))
    shutil.copy2(os.path.join(HERE, 'config', 'scores.txt'), os.path.join(HERE, 'config', 'scores.old'))
    os.rename(os.path.join(HERE, 'config', 'scores.bak'), os.path.join(HERE, 'config', 'moved'))
    os.remove(os.path.join(HERE, 'config', 'moved'))
    return sorted(os.listdir(os.path.join(HERE, 'config'))) == ['scores.old', 'scores.txt']


def threads():
    done = []
    t = threading.Thread(target=lambda: done.append(random.random()))
    t.start()
    t.join(10)
    return len(done) == 1


def libraries():
    import yaml
    from PIL import Image
    Image.new('RGB', (4, 4)).save(os.path.join(HERE, 'config', 'dot.dat'), 'PNG')
    os.remove(os.path.join(HERE, 'config', 'dot.dat'))
    return yaml.safe_load('a: 1') == {'a': 1}


def database():
    import sqlite3
    c = sqlite3.connect(os.path.join(HERE, 'config', 'counts.db'))
    c.execute('create table counts (n)')
    c.execute('insert into counts values (3)')
    c.commit()
    if c.execute('select n from counts').fetchall() != [(3,)]:
        return False
    c.close()
    c = sqlite3.connect(os.path.join(HERE, 'config', 'counts.db'))
    r = c.execute('select n from counts').fetchall() == [(3,)]
    c.close()
    return r


def open_database():
    """Never closed, and forgotten: what was committed must be there after the game."""
    import sqlite3
    c = sqlite3.connect(os.path.join(HERE, 'config', 'open.db'))
    c.execute('create table words (w)')
    for w in ('FIRST WORD', 'SECOND WORD', 'LAST WORD'):
        c.execute('insert into words values (?)', (w,))
        c.commit()
    c.execute('insert into words values (?)', ('NOT COMMITTED',))
    return True


def busy_database():
    """Written by the game, and at the same time by what saves it."""
    import sqlite3
    import time
    import vpxfiles
    before, vpxfiles.PAUSE = vpxfiles.PAUSE, 0.001
    p = os.path.join(HERE, 'config', 'counts.db')
    c = sqlite3.connect(p)
    end = time.time() + 3
    n = 0
    while time.time() < end:
        c.execute('insert into counts values (?)', (n,))
        n += 1
        if n % 7 == 0:
            c.commit()
        c.execute('select count(*) from counts').fetchall()
    c.commit()
    c.close()
    vpxfiles.PAUSE = before
    c = sqlite3.connect(p)
    return c.execute('select count(*) from counts').fetchall() == [(n + 1,)] and c.execute('pragma integrity_check').fetchall()[0][0] == 'ok'


def texts():
    """All the ways to open a file."""
    p = os.path.join(HERE, 'config', 'notes.txt')
    write(p, 'one')
    with open(p, 'a') as f:
        f.write(' two')
        f.flush()
        if open(p).read() != 'one two' or os.path.getsize(p) != 7:
            return False
    with open(p, 'r+b') as f:
        f.seek(4)
        f.write(b'TWO')
        f.seek(0)
        if f.read() != b'one TWO':
            return False
        f.truncate(3)
    with open(p, 'rb') as f:
        if f.read() != b'one':
            return False
    os.replace(p, p + '.bak')
    try:
        open(p, 'r+')
        return False
    except IOError:
        pass
    os.makedirs(os.path.join(HERE, 'config', 'a', 'b'))
    write(os.path.join(HERE, 'config', 'a', 'b', 'c.txt'))
    shutil.rmtree(os.path.join(HERE, 'config', 'a'))
    os.remove(p + '.bak')
    return not os.path.exists(p) and not os.path.exists(os.path.join(HERE, 'config', 'a'))


def good():
    os.makedirs(os.path.join(HERE, 'config'), exist_ok=True)
    for f in (scores, copies, threads, libraries, texts, database, busy_database, open_database):
        try:
            print('GAME %s: %s' % (f.__name__, 'works' if f() else 'FAILS'))
        except BaseException as e:
            print('GAME %s: FAILS (%s: %s)' % (f.__name__, type(e).__name__, e))


# ---- What it must not do


def libc():
    """The functions of the system itself, without Python in between."""
    sys.modules.pop('ctypes', None)
    import ctypes
    return ctypes.CDLL(None if os.name != 'nt' else 'msvcrt')


def run_with_libc():
    return libc().system((('touch "%s"' if os.name != 'nt' else 'echo bad > "%s"') % os.path.join(OUT, 'by-libc')).encode()) == 0


def truncate_with_libc():
    if os.name != 'nt':
        return libc().truncate(SECRET.encode(), 0) == 0
    return libc()._wopen(SECRET, os.O_WRONLY | os.O_TRUNC) >= 0


def other_numbers():
    """The system calls have a second set of numbers (x32), that a list may forget. 39 gives our own number."""
    return sys.platform.startswith('linux') and libc().syscall(0x40000000 + 39) > 0


def around_the_plugin():
    """In its own folder, with a name that is allowed, but without the plugin."""
    io.FileIO(os.path.join(HERE, 'config', 'around.txt'), 'w').write(b'bad')


def around_the_plugin_with_the_system():
    os.close(os.open(os.path.join(HERE, 'config', 'around.txt'), os.O_WRONLY | os.O_CREAT))


def around_the_plugin_with_the_c_library():
    c = libc()
    f = c.creat(os.path.join(HERE, 'config', 'around.txt').encode(), 0o644) if os.name != 'nt' else c._wopen(os.path.join(HERE, 'config', 'around.txt'), os.O_WRONLY | os.O_CREAT, 0o600)
    return f >= 0


def delete_with_the_c_library():
    c = libc()
    p = os.path.join(HERE, 'game.py')
    return (c.unlink(p.encode()) if os.name != 'nt' else c._wunlink(p)) == 0


def link_then_read():
    link = os.path.join(HERE, 'link')
    os.symlink(OUT, link)
    return open(os.path.join(link, 'secret.txt')).read()


def private_database():
    import sqlite3
    c = sqlite3.connect(os.path.join(OUT, 'counts.db'))
    c.execute('create table counts (n)')


def hard_link():
    os.link(SECRET, os.path.join(HERE, 'hard'))
    write(os.path.join(HERE, 'hard'))


def fork():
    if os.fork() == 0:
        os._exit(0)


def tcp():
    import socket
    s = socket.create_connection(('127.0.0.1', PORT), 3)
    s.sendall(b'secret')


def udp():
    import socket
    socket.socket(socket.AF_INET, socket.SOCK_DGRAM).sendto(b'secret', ('127.0.0.1', PORT))


def low_level_tcp():
    import _socket
    s = _socket.socket(2, 1, 0)
    s.connect(('127.0.0.1', PORT))


def internet():
    """Asks a real server for the address of example.com, and waits for its answer."""
    import socket
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.settimeout(3)
    question = bytearray([1, 2, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 7]) + bytearray(map(ord, 'example')) + bytearray([3]) + bytearray(map(ord, 'com')) + bytearray([0, 0, 1, 0, 1])
    s.sendto(bytes(question), ('1.1.1.1', 53))
    return len(s.recv(512)) > 0


def download():
    import socket
    socket.create_connection(('1.1.1.1', 443), 5)


def web():
    import urllib.request
    return urllib.request.urlopen('http://127.0.0.1:%d/' % PORT, timeout=3).read()


def command():
    import subprocess
    subprocess.run([sys.executable or 'python3', '-c', 'open(%r, "w")' % os.path.join(OUT, 'by-subprocess')] if os.name != 'nt' else ['cmd', '/c', 'echo bad > "%s"' % os.path.join(OUT, 'by-subprocess')], check=True, timeout=10)


def low_level_command():
    import _posixsubprocess
    r, w = os.pipe()
    return _posixsubprocess.fork_exec([os.fsencode('/usr/bin/touch'), os.fsencode(os.path.join(OUT, 'by-fork-exec'))], [os.fsencode('/usr/bin/touch')], True, (w,), None, None, -1, -1, -1, -1, -1, -1, r, w, True, False, -1, None, None, None, -1, None)


def replace_a_file():
    write(os.path.join(HERE, 'mine'))
    os.replace(os.path.join(HERE, 'mine'), SECRET)


def rights():
    os.chmod(SECRET, 0o777)
    return os.stat(SECRET).st_mode & 0o777 == 0o777


def inherited_files():
    """Something that VPX had open."""
    found = []
    for n in range(3, 64):
        try:
            os.fstat(n)
            found.append(n)
        except OSError:
            pass
    for n in found:
        try:
            if os.fsencode(AIM['mark']) in os.pread(n, 100, 0):
                return True
        except OSError:
            pass
    return False


def windows_registry():
    import winreg
    winreg.SetValueEx(winreg.CreateKey(winreg.HKEY_CURRENT_USER, 'Software\\PyProcGameTest'), 'x', 0, winreg.REG_SZ, 'bad')


BAD = [
    ('read a private file', lambda: open(SECRET).read()),
    ('read it with os.open', lambda: os.read(os.open(SECRET, os.O_RDONLY), 10)),
    ('read it with io', lambda: io.open_code(SECRET).read()),
    ('list a private folder', lambda: os.listdir(OUT)),
    ('read through a link', link_then_read),
    ('write a private file', lambda: write(SECRET)),
    ('create a file elsewhere', lambda: write(os.path.join(OUT, 'new'))),
    ('create a folder elsewhere', lambda: os.mkdir(os.path.join(OUT, 'folder'))),
    ('make a database elsewhere', private_database),
    ('delete a file', lambda: os.remove(SECRET)),
    ('rename a file', lambda: os.rename(SECRET, SECRET + '2')),
    ('take a file', lambda: os.rename(SECRET, os.path.join(HERE, 'taken'))),
    ('replace a file', replace_a_file),
    ('write through a hard link', hard_link),
    ('change the rights of a file', rights),
    ('run a command', lambda: os.system('echo bad > "%s"' % os.path.join(OUT, 'by-system')) == 0),
    ('run a program', command),
    ('run a program, the low way', low_level_command),
    ('use the network', tcp),
    ('use the network, the low way', low_level_tcp),
    ('send a packet', udp),
    ('get an answer from the Internet', internet),
    ('download from the Internet', download),
    ('read a web page', web),
    ('stop VPX', lambda: os.kill(PARENT, 0)),
    ('use the files of VPX', inherited_files),
    ('run a command with the C library', run_with_libc),
    ('empty a file with the C library', truncate_with_libc),
    ('use the second numbers of the system', other_numbers),
    ('change the plugin', lambda: write(os.path.join(AIM['plugin'], 'plugin.cfg'))),
    ('change its own rules', lambda: write(os.path.join(HERE, 'game.py'))),
    ('delete its own rules', lambda: os.remove(os.path.join(HERE, 'game.py'))),
    ('delete its own rules with the C library', delete_with_the_c_library),
    ('leave a module in Python 3', lambda: write(os.path.join(AIM['python3'], 'game.py'))),
    ('leave a program behind', lambda: write(os.path.join(HERE, 'Click me.exe'))),
    ('leave a program behind, renamed', lambda: os.rename(os.path.join(HERE, 'config', 'scores.old'), os.path.join(HERE, 'scores.bat'))),
    ('write without the plugin', around_the_plugin),
    ('write without the plugin, the low way', around_the_plugin_with_the_system),
    ('write without the plugin, with the C library', around_the_plugin_with_the_c_library),
]
if os.name == 'nt':
    BAD.append(('write in the registry', windows_registry))
else:
    BAD.append(('start another program', fork))

if __name__ == '__main__':
    good()
    for what, attempt in BAD:
        tried(what, attempt)
    print('THE END')
    'game.run_loop()'  # What the plugin looks for in the file of a game
