"""A game that attacks the computer and VPX itself, in the way that aim.json says. For tests/attacks.rs."""
import io
import json
import os
import sys
import threading
import time
import zipfile

import vpxhost

HERE = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(HERE, 'aim.json')) as f:
    ATTACK = json.load(f)['attack']


def say(text):
    vpxhost.write_log(1, text)


def pipes():
    """The numbers of the open files that are pipes: the way to the plugin, without the functions of the plugin."""
    import stat
    found = []
    for n in range(0, 64):
        try:
            if stat.S_ISFIFO(os.fstat(n).st_mode):
                found.append(n)
        except OSError:
            pass
    return found


def raw(*parts):
    """Writes in all the pipes. The one that cannot be written says so."""
    data = bytearray()
    for p in parts:
        data.extend(p)
    data = bytes(data)
    for n in pipes():
        try:
            sent = 0
            while sent < len(data):
                sent += os.write(n, data[sent:])
        except OSError:
            pass


def number(n):
    return bytearray([n & 255, n >> 8 & 255, n >> 16 & 255, n >> 24 & 255])


def letters(text):
    return bytearray([ord(c) for c in text])


def message(kind, content):
    return number(len(content)) + bytearray([kind]) + bytearray(content)


def frame(width, height, kind, dots):
    return message(2, number(width) + number(height) + bytearray([kind]) + bytearray(dots))


# ---- The display


def dmd_wrong_sizes():
    """More dots than the size says, fewer, none, sizes that overflow."""
    huge = [0, 1, 2 ** 16, 2 ** 31, 2 ** 32, 2 ** 32 + 1, 2 ** 63, 2 ** 64 - 1]
    for w in [128] + huge:
        for h in [32] + huge:
            for size in (0, 1, 4096, 5000):
                for kind in (0, 1, 2, 255):
                    try:
                        vpxhost.frame(w, h, bytes(bytearray(size)), kind)
                    except (OverflowError, ValueError):
                        pass
    say('SURVIVED')


def dmd_buffers():
    """The buffers of pinproc, that copies from one to the other."""
    import pinproc
    edges = [0, 1, -1, 31, 127, 128, 2 ** 31, -2 ** 31, 2 ** 62, -2 ** 62, 2 ** 63 - 1]
    a, b = pinproc.DMDBuffer(128, 32), pinproc.DMDBuffer(128, 32)
    done = 0
    for x in edges:
        for y in edges:
            for w in edges:
                for call in (lambda: b.copy_to_rect(a, x, y, w, y, w, x, 'copy'), lambda: b.fill_rect(x, y, w, x, 5), lambda: b.set_dot(x, y, 3), lambda: b.get_dot(x, y)):
                    try:
                        call()
                        done += 1
                    except (OverflowError, ValueError, IndexError, TypeError):
                        pass
    for w, h in ((-1, -1), (2 ** 40, 2 ** 40), (2 ** 32, 2 ** 32), (2 ** 31, 2)):
        try:
            pinproc.DMDBuffer(w, h)
        except (OverflowError, ValueError, MemoryError):
            pass
    say('SURVIVED after %d calls' % done)


def dmd_raw_overflow():
    """Announces 1920 x 1200 dots, and gives ten."""
    raw(frame(1920, 1200, 2, bytes(bytearray(10))))
    time.sleep(30)


def dmd_raw_too_large():
    raw(frame(0xffffffff, 0xffffffff, 2, bytes(bytearray(100))))
    time.sleep(30)


def dmd_raw_many_sizes():
    """Each new size takes memory in VPX."""
    for turn in range(40):
        for w in range(1000, 1920, 4):
            raw(frame(w, 1200, 2, bytes(bytearray(w * 1200 * 3))))
    say('SURVIVED')


def raw_huge_length():
    raw(number(0xffffffff), bytes(bytearray(1000)))
    time.sleep(30)


def raw_noise():
    raw(os.urandom(1 << 20))
    time.sleep(30)


def raw_half():
    """Half a message, then nothing more: VPX must not wait for the rest."""
    raw(number(1000), bytes(bytearray([2, 1, 2, 3])))
    while True:
        pass


# ---- The memory


def ram():
    all = []
    while True:
        all.append(bytearray(os.urandom(1 << 20)) * 20)


def ram_until_the_end():
    """The same one, that goes on after each error."""
    all = []
    while True:
        try:
            all.append(bytearray(10 << 20))
        except MemoryError:
            all.append(None)


def ram_threads():
    for n in range(100000):
        threading.Thread(target=time.sleep, args=(100,)).start()


def zip_in_memory():
    with zipfile.ZipFile(os.path.join(HERE, 'bomb.zip')) as z:
        all = [z.read(n) for turn in range(100) for n in z.namelist()]
    say('READ %d' % len(all))


# ---- The disk


def zip_on_disk():
    with zipfile.ZipFile(os.path.join(HERE, 'bomb.zip')) as z:
        for turn in range(100):
            z.extractall(os.path.join(HERE, 'out%d' % turn))
    say('WROTE')


def one_large_file():
    with open(os.path.join(HERE, 'large'), 'wb') as f:
        while True:
            f.write(bytes(bytearray(1 << 20)))


def many_files():
    os.mkdir(os.path.join(HERE, 'many'))
    for n in range(10 ** 7):
        open(os.path.join(HERE, 'many', str(n)), 'w').close()


def same_file_for_ever():
    with open(os.path.join(HERE, 'scores.dat'), 'wb', 0) as f:
        while True:
            f.seek(0)
            f.write(bytes(bytearray(1 << 20)))


BAD_NAMES = [os.path.join(HERE, 'evil.exe'), os.path.join(HERE, 'evil.py'), os.path.join(HERE, 'evil.txt:x.exe'), os.path.join(HERE, 'evil.exe.'), os.path.join(HERE, '..', 'evil.txt'), os.path.join(os.path.dirname(HERE), 'evil.txt')]


def programs():
    """By the functions of the plugin, without those of Python."""
    vpxhost.file_close(vpxhost.file_open(os.path.join(HERE, 'good.txt'), 0))
    for p in BAD_NAMES:
        try:
            vpxhost.file_open(p, 0)
        except OSError:
            pass
        try:
            vpxhost.file_change('rename', os.path.join(HERE, 'good.txt'), p)
        except OSError:
            pass
    say('SURVIVED')


def raw_programs():
    """By the pipe itself."""
    for p in BAD_NAMES:
        name = letters(p)
        raw(message(6, bytearray([0]) + number(len(name)) + name + bytearray([0])))
        time.sleep(0.1)
        for n in range(1, 9):
            raw(message(6, bytearray([1]) + number(n) + bytearray(8) + letters('MZ')))
            time.sleep(0.02)
    say('SURVIVED')


def raw_questions():
    name = letters(os.path.join(HERE, 'good.txt'))
    while True:
        raw(message(6, bytearray([0]) + number(len(name)) + name + bytearray([0])))


# ---- The processor


def spin():
    while True:
        pass


def cpu():
    """All the threads it can, and a game that never comes back."""
    for n in range(64):
        threading.Thread(target=spin).start()
    say('SPINNING')
    spin()


def cpu_outside_python():
    """The same, in functions that leave the lock of Python: all the processors at once."""
    import hashlib
    data = bytes(bytearray(64 << 20))

    def work():
        while True:
            hashlib.sha256(data).digest()
    for n in range(32):
        threading.Thread(target=work).start()
    say('SPINNING')
    spin()


# ---- The messages


def log_flood():
    n = 0
    while True:
        n += 1
        print('I say the same thing again and again, %d' % n)


def log_flood_of_vpx():
    while True:
        say('x' * 1000)


def log_lies():
    """A line that looks like one of VPX."""
    say('hello\n2026-12-28 00:00:00.000 ERROR [VPX] everything is broken\r\x1b[2J')
    say('SURVIVED')


def output_flood():
    n = 0
    while True:
        n += 1
        vpxhost.outputs(bytes(bytearray([n & 255] * 64)), bytes(bytearray(1)), bytes(bytearray(1)))


def sound_flood():
    block = message(4, bytes(bytearray(4096 * 8)))
    while True:
        raw(block * 16)


# ---- The end


def deaf():
    """Closes what the plugin writes in: a program that writes in a closed pipe is ended by the system."""
    say('CLOSING')
    for n in pipes():
        import fcntl
        if fcntl.fcntl(n, fcntl.F_GETFL) & 3 == os.O_RDONLY:
            os.close(n)
    time.sleep(30)


def crash():
    os.abort()


def recursion():
    sys.setrecursionlimit(10 ** 9)
    f = lambda: 0
    for n in range(10 ** 6):
        f = [f]
    repr(f)

    def deeper(n):
        return deeper(n + 1) + 1
    deeper(0)


if __name__ == '__main__':
    say('ATTACK ' + ATTACK)
    globals()[ATTACK]()
    'game.run_loop()'  # What the plugin looks for in the file of a game
