"""files.py : the files a game writes, from the side of the game.

The system gives a game its folder to read only. What it writes goes through the pipe: the plugin opens the file, writes
it, or refuses. Here `open`, `os` and `sqlite3` learn that way, so that a game sees no difference. Nothing here protects
anything: a game that goes around it finds a folder where it cannot write.
"""
import builtins, io, os, shutil, threading, time, weakref

import vpxhost

ready = False  # Without a plugin (tests of the converter), the files are written as usual
read = io.open  # The real one
NEW, KEEP, OLD, FIRST = range(4)
PIECE = 64 << 10  # The plugin makes a game wait that writes too much: a short time for each piece


def full(path):
    return os.path.abspath(os.fsdecode(path))


class Stream(io.RawIOBase):
    """A file that the plugin writes. It is read where it is."""
    def __init__(self, path, mode):
        self.name, self.mode, self.file, self.reader, self.at = path, mode, None, None, 0
        self.path, self.adds = full(path), 'a' in mode
        self.file = vpxhost.file_open(self.path, FIRST if 'x' in mode else NEW if 'w' in mode else KEEP if self.adds else OLD)
        self.reader = read(self.path, 'rb', 0)
        if self.adds:
            self.at = self.size()

    def size(self): return os.stat(self.path).st_size
    def readable(self): return '+' in self.mode
    def writable(self): return True
    def seekable(self): return True
    def fileno(self): return self.reader.fileno()
    def isatty(self): return False
    def tell(self): return self.at

    def seek(self, to, whence=0):
        self.at = max(0, to + (0, self.at, self.size() if whence == 2 else 0)[whence])
        return self.at

    def readinto(self, b):
        self.reader.seek(self.at)
        n = self.reader.readinto(b)
        self.at += n
        return n

    def write(self, b):
        b = memoryview(b).cast('B')[:PIECE]
        if self.adds:
            self.at = self.size()
        vpxhost.file_write(self.file, self.at, bytes(b), self.path)
        self.at += len(b)
        return len(b)

    def truncate(self, size=None):
        size = self.at if size is None else size
        vpxhost.file_cut(self.file, size, self.path)
        return size

    def close(self):
        if self.closed:
            return
        super().close()
        if self.reader:
            self.reader.close()
        if self.file:
            vpxhost.file_close(self.file)


class Nowhere(io.RawIOBase):
    """os.devnull, that Windows refuses to a program in a box."""
    def writable(self): return True
    def write(self, b): return len(b)


writers = weakref.WeakSet()  # What is still open at the end is written too


def open_(file, mode='r', buffering=-1, encoding=None, errors=None, newline=None, closefd=True, opener=None):
    if not set(mode) & set('wax+') or not isinstance(file, (str, bytes, os.PathLike)):
        return read(file, mode, buffering, encoding, errors, newline, closefd, opener)
    if len(set(mode) & set('rwax')) != 1 or set(mode) - set('rwaxbt+') or ('b' in mode and 't' in mode):
        raise ValueError('invalid mode: %r' % mode)
    raw = Nowhere() if os.fsdecode(file) == os.devnull else Stream(file, mode)
    if buffering == 0 and 'b' in mode:
        return raw
    size = buffering if buffering > 1 else 64 << 10
    f = io.BufferedRandom(raw, size) if raw.readable() else io.BufferedWriter(raw, size)
    if 'b' not in mode:
        f = io.TextIOWrapper(f, encoding, errors, newline, line_buffering=buffering == 1)
        f.mode = mode
    writers.add(f)
    return f


# ---- The functions of `os` that change files --------------------------------------------------------------


def change(what, count=1):
    def f(*paths, **k):
        if any(k.get(n) is not None for n in ('dir_fd', 'src_dir_fd', 'dst_dir_fd')):
            raise NotImplementedError('dir_fd')
        paths = [full(p) for p in [*paths[:count], *(k[n] for n in ('path', 'src', 'dst', 'name') if n in k)][:count]]
        vpxhost.file_change(what, paths[0], paths[-1])
    return f


def access(real):
    # A file that the plugin would write is not one that the system lets write
    return lambda path, mode, **k: real(path, mode & ~os.W_OK, **k)


# ---- Databases --------------------------------------------------------------------------------------------

databases = set()  # Not a weak one: games forget to close them, and the end is still to be written
busy = threading.RLock()
turning = []
PAUSE = 2.0  # Seconds between two copies on the disk, for 16 kB: some games count each switch


def connect(sqlite3, path, *a, factory=None, **k):
    """A database that lives in memory. After what it is told to keep, the plugin writes it."""
    if not ready or k.get('uri') or os.fsdecode(path) in ('', ':memory:'):
        return sqlite3.connect(path, *a, **k, **({'factory': factory} if factory else {}))
    path = full(path)
    vpxhost.file_close(vpxhost.file_open(path, KEEP))  # Refused now rather than later
    base = factory or sqlite3.Connection

    def kept(f):
        """Alone, `turn` looks at the databases too. Then what the function changed is written."""
        def g(self, *a):
            with busy:
                r = f(self, *a)
                (self if isinstance(self, Database) else self.connection).keep()
                return r
        return g

    class Cursor(sqlite3.Cursor):
        execute, executemany, executescript = kept(sqlite3.Cursor.execute), kept(sqlite3.Cursor.executemany), kept(sqlite3.Cursor.executescript)

    class Database(base):
        saved, last, pause = None, 0.0, 0.0
        commit, __exit__ = kept(base.commit), kept(base.__exit__)

        def cursor(self, factory=Cursor):
            return super().cursor(factory)

        def now(self):
            """Changes with the content."""
            c = sqlite3.Cursor(self)
            c.row_factory = None
            return self.total_changes, c.execute('pragma schema_version').fetchone()[0]

        def keep(self, at_once=False):
            with busy:
                if self.saved is None or self.in_transaction or (now := self.now()) == self.saved or not (at_once or real_time() - self.last > self.pause):
                    return
                content = self.serialize()
                with open_(path + '.new', 'wb') as f:
                    f.write(content)
                self.pause = PAUSE * max(1, len(content) / 16384)
                vpxhost.file_change('rename', path + '.new', path)
                self.saved, self.last = now, real_time()

        def close(self):
            with busy:
                if self.saved is not None:
                    if self.in_transaction:
                        self.rollback()
                    self.keep(True)
                    self.saved = None
                    databases.discard(self)
                super().close()

    k['check_same_thread'] = False  # `turn` writes them too
    d = sqlite3.connect(':memory:', *a, factory=Database, **k)
    with read(path, 'rb') as f:
        content = bytearray(f.read())
    if content[18:20] == b'\2\2':
        content[18:20] = b'\1\1'  # With a journal beside it, that a database in memory cannot have
    if content:
        d.deserialize(bytes(content))
    d.saved = d.now()
    if not turning:
        turning.append(threading.Thread(target=turn, daemon=True))
        turning[0].start()
    databases.add(d)
    return d


def turn():
    """What was told to be kept too soon after the last time."""
    while True:
        wait(PAUSE)
        for d in list(databases):
            try:
                d.keep()
            except Exception:
                pass  # Closed, or refused and said in the log


real_time, wait = time.monotonic, time.sleep


def finish():
    """The game is over: what it left open is written."""
    for f in list(writers):
        try:
            f.flush()
        except (OSError, ValueError):
            pass
    for d in list(databases):
        try:
            d.close()  # Without what was never committed
        except Exception as e:
            vpxhost.write_log(2, 'A database was not written: %s' % e)


def install():
    global ready
    if ready:
        return
    ready = True
    builtins.open = io.open = open_
    os.access = access(os.access)
    os.mkdir, os.rmdir = change('mkdir'), change('rmdir')
    os.remove = os.unlink = change('remove')
    os.rename = os.replace = change('rename', 2)
    # The rights and the dates of a file are for the plugin
    os.chmod = os.utime = os.fsync = shutil.copymode = shutil.copystat = lambda *a, **k: None
    # The copies of the system do not know our files
    shutil.copy2 = shutil.copy
    shutil._HAS_FCOPYFILE = shutil._USE_CP_SENDFILE = shutil._USE_CP_COPY_FILE_RANGE = False
    shutil._rmtree_impl = shutil._rmtree_unsafe
