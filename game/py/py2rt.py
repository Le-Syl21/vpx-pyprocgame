"""Runs Python 2 modules in Python 3, unchanged.

The sources go through the syntax converter (src/py2.rs); this file gives the converted modules what behaved
differently in Python 2. Nothing here changes the modules of Python 3 itself: a Python 2 module gets its own builtins,
and its own version of the standard modules whose behaviour changed (`struct`, `StringIO`, `Queue`...).

Text and bytes: a Python 2 `str` holds bytes. Here it is a `str` whose characters are the bytes (Latin-1), so files
opened in binary mode return `str` too, and `data[0] == 'R'` or `ord(data[0])` work as they did.
"""
import ast
import builtins
import functools
import hashlib
import importlib
import importlib.abc
import importlib.util
import io
import marshal
import math
import operator
import os
import re
import sys
import types
import warnings

VERSION = 1

# ---- Text and bytes ---------------------------------------------------------------------------------------


def to_bytes(s):
    return s.encode('latin-1', 'replace') if isinstance(s, str) else bytes(s) if not isinstance(s, bytes) else s


def to_str(b):
    return b.decode('latin-1') if isinstance(b, (bytes, bytearray, memoryview)) else b


def text_borders(f):
    """A function that takes and gives bytes, called with Python 2 strings."""
    @functools.wraps(f)
    def g(*a, **k):
        r = f(*[to_bytes(v) if isinstance(v, str) else v for v in a], **k)
        return tuple(to_str(v) for v in r) if isinstance(r, tuple) else to_str(r)
    return g


# ---- Paths: the game believes it runs in its own folder ------------------------------------------------------

cwd = None  # The folder of the game: the one of VPX must not change
aliases = []  # Folders where a path of another computer (C:\\P-ROC\\shared\\dmd) is looked for


def any_case(p):
    """Upper and lower case were the same on the computer of the author."""
    if os.sep != '/' or os.path.lexists(p):
        return p
    # Nobody may look in the folders above the game
    top = next((t for t in [cwd] + aliases if t and p.startswith(t.rstrip('/') + '/')), None)
    if not top:
        return p
    at, rest = (top, p[len(top):].strip('/').split('/'))
    for i, c in enumerate(rest):
        n = os.path.join(at, c)
        if not os.path.lexists(n) and c not in ('', '.', '..'):
            try:
                n = next(os.path.join(at, e) for e in os.listdir(at) if e.lower() == c.lower())
            except (StopIteration, OSError):
                return os.path.join(at, *rest[i:])
        at = n
    return at


def resolve(p):
    """The real path of a file, whatever the system it was written for."""
    if not isinstance(p, str) or not p:
        return p
    if os.sep == '/' and '\\' in p:
        p = p.replace('\\', '/')
    q = os.path.join(cwd, p) if cwd else p
    if os.path.lexists(q):
        return q
    foreign = re.match(r'[A-Za-z]:', p)
    if foreign or p[0] in '/\\':  # Python does not call /Users/x absolute on Windows
        # A folder of the computer of the author: C:\\P-ROC\\shared\\dmd\\x.dmd is the shared/dmd/x.dmd we have
        parts = [c for c in p.replace('\\', '/').split('/') if c and c != '.']
        for end in (len(parts), len(parts) - 1):  # The file, or the folder of a file to create
            for i in range(1, end):
                for d in aliases:
                    r = os.path.join(d, *parts[i:end])
                    if os.path.exists(r):
                        return os.path.join(r, *parts[end:])
        if foreign:
            return q
    r = any_case(q)
    if p[0] not in '/\\' and not os.path.lexists(r):
        # ./games/jd/sound/x.wav, from the folder where the author started the game: our sound/x.wav
        parts = [c for c in p.replace('\\', '/').split('/') if c and c not in ('.', '..')]
        for i in range(len(parts) - 1):  # At least a folder and the file
            for d in aliases:
                n = any_case(os.path.join(d, *parts[i:]))
                if os.path.isfile(n):
                    return n
    return r


def paths(module, *names, count=1):
    """Functions of a module whose first arguments are paths."""
    def wrap(f):
        @functools.wraps(f)
        def g(*a, **k):
            return f(*[resolve(v) for v in a[:count]], *a[count:], **k)
        return g
    return {n: wrap(getattr(module, n)) for n in names if hasattr(module, n)}


class File:
    """The Python 2 file object, over a binary file."""
    softspace = 0
    encoding = errors = None

    def __init__(self, name, mode='r', buffering=-1):
        self.name, self.mode = name, mode
        self.universal = 'b' not in mode
        m = mode.replace('U', '').replace('t', '').replace('b', '') or 'r'
        self._f = io.open(resolve(name), (m if m[0] in 'rwa' else 'r' + m) + 'b')
        self._rest = b''

    def _text(self, b):
        # Games made on Windows are read on any system
        return to_str(b.replace(b'\r\n', b'\n') if self.universal else b)

    def read(self, n=-1):
        return self._text(self._f.read(-1 if n is None else n))

    def readline(self, n=-1):
        return self._text(self._f.readline(n))

    def readlines(self, hint=-1):
        return [self._text(l) for l in self._f.readlines(hint)]
    xreadlines = readlines

    def write(self, s):
        self.softspace = 0
        self._f.write(to_bytes(s) if isinstance(s, (str, bytes, bytearray, memoryview)) else to_bytes(str(s)))

    def writelines(self, l):
        for s in l:
            self.write(s)

    def __iter__(self):
        return self

    def __next__(self):
        l = self.readline()
        if not l:
            raise StopIteration
        return l
    next = __next__

    def __enter__(self):
        return self

    def __exit__(self, *a):
        self.close()

    # Written one by one: file.close(f) is a way to say f.close()
    def close(self): self._f.close()
    def flush(self): self._f.flush()
    def seek(self, *a): self._f.seek(*a)
    def tell(self): return self._f.tell()
    def fileno(self): return self._f.fileno()
    def isatty(self): return False
    def truncate(self, *a): self._f.truncate(*a)
    closed = property(lambda self: self._f.closed)

    def __getattr__(self, n):
        if n == '_f':
            raise AttributeError(n)
        return getattr(self._f, n)

    def __repr__(self):
        return '<%s file %r, mode %r>' % ('closed' if self._f.closed else 'open', self.name, self.mode)


class Wrapped(File):
    """A Python 2 file over a binary file already open."""
    def __init__(self, f, name=''):
        self.name, self.mode, self.universal, self._f = name, 'rb', False, f


# ---- Builtins ---------------------------------------------------------------------------------------------


def rank(v):
    """Python 2 could order anything: None, then the numbers, then the other types by name."""
    if v is None:
        return ''
    return '\x00' if isinstance(v, (int, float)) else type(v).__name__


def compare(native):
    def f(a, b):
        try:
            return native(a, b)
        except TypeError:
            if type(a) is type(b) and isinstance(a, (tuple, list)):
                # The first different elements decide
                for x, y in zip(a, b):
                    if x is not y and x != y:
                        return f(x, y)
                return native(len(a), len(b))
            x, y = rank(a), rank(b)
            return native(x, y) if x != y else native(id(a), id(b))
    return f


py2lt_, py2gt_, py2le_, py2ge_ = (compare(getattr(operator, n)) for n in ('lt', 'gt', 'le', 'ge'))


def cmp(a, b):
    if a == b:
        return 0
    return -1 if py2lt_(a, b) else 1


order = functools.cmp_to_key(cmp)


def _key(cmp_, key):
    if cmp_ is None:
        return key
    k = functools.cmp_to_key(cmp_)
    return k if key is None else lambda v: k(key(v))


def sorted_(it, cmp=None, key=None, reverse=False):
    l = list(it)
    sort(l, cmp, key, reverse)
    return l


def sort(l, cmp=None, key=None, reverse=False):
    k = _key(cmp, key)
    copy = l[:]
    try:
        l.sort(key=k, reverse=bool(reverse))
    except TypeError:
        l[:] = copy
        l.sort(key=(lambda v: order(k(v))) if k else order, reverse=bool(reverse))


def _best(native, better):
    def f(*a, **k):
        try:
            return native(*a, **k)
        except TypeError:
            if not a or k.keys() - {'key'} or (len(a) == 1 and not hasattr(a[0], '__iter__')):
                raise
            key = k.get('key') or (lambda v: v)
            values = iter(a[0] if len(a) == 1 else a)
            r = next(values)
            for v in values:
                if better(key(v), key(r)):
                    r = v
            return r
    return f


def py2div_(a, b):
    if isinstance(a, int) and isinstance(b, int):
        return a // b
    return a / b


def py2raise_(e, value=None, trace=None):
    if isinstance(e, type) and issubclass(e, BaseException):
        if value is None:
            e = e()
        elif isinstance(value, e):
            e = value
        else:
            e = e(*value) if isinstance(value, tuple) else e(value)
    elif not isinstance(e, BaseException):
        e = TypeError('exceptions must be old-style classes or derived from BaseException, not ' + type(e).__name__)
    return e.with_traceback(trace) if trace is not None else e


def round_(x, n=0):
    x = float(x)
    if not math.isfinite(x):
        return x
    # The exact decimal value decides, and a half goes away from zero
    from decimal import Decimal, ROUND_HALF_UP
    return float(Decimal(x).quantize(Decimal(1).scaleb(-n), rounding=ROUND_HALF_UP)) if abs(x) < 1e15 else x


def range_(*a):
    return list(builtins.range(*[int(v) for v in a]))


def xrange_(*a):
    return builtins.range(*[int(v) for v in a])


def map_(f, *seqs):
    if len(seqs) == 1:
        return [v for v in seqs[0]] if f is None else [f(v) for v in seqs[0]]
    import itertools
    rows = itertools.zip_longest(*seqs)
    return list(rows) if f is None else [f(*r) for r in rows]


def filter_(f, seq):
    r = [v for v in seq if (v if f is None else f(v))]
    return ''.join(r) if isinstance(seq, str) else tuple(r) if isinstance(seq, tuple) else r


def zip_(*a):
    return list(builtins.zip(*a))


def ord_(c):
    return c if isinstance(c, int) else builtins.ord(c)


def reduce_(*a):
    return functools.reduce(*a)


def int_like(cls):
    """`long`: an int to every isinstance."""
    class Meta(type):
        def __instancecheck__(self, v):
            return isinstance(v, cls)

        def __subclasscheck__(self, c):
            return issubclass(c, cls)

        def __call__(self, *a):
            return cls(*a)
    return Meta('long', (), {})


class Unicode(type):
    """`unicode` and `basestring`: every string is one."""
    def __instancecheck__(self, v):
        return isinstance(v, str)

    def __subclasscheck__(self, c):
        return issubclass(c, str)

    def __call__(self, v='', encoding=None, errors='strict'):
        return decode(v, encoding, errors) if encoding and isinstance(v, (str, bytes)) else str(v)

    def __eq__(self, o):
        return o is str or o is self

    def __hash__(self):
        return hash(str)


def execfile(name, g=None, l=None):
    f = sys._getframe(1)
    g = f.f_globals if g is None else g
    with io.open(resolve(name), 'rb') as s:
        exec(compile_source(s.read(), name), prepare(g), g if l is None else l)


def exec_(code, g=None, l=None):
    f = sys._getframe(1)
    if g is None:
        g, l = f.f_globals, (f.f_locals if l is None else l)
    if isinstance(code, (str, bytes)):
        code = compile_source(to_bytes(code) if isinstance(code, bytes) else code.encode('utf-8', 'surrogateescape'), '<string>')
    exec(code, prepare(g), g if l is None else l)


def eval_(code, g=None, l=None):
    f = sys._getframe(1)
    if g is None:
        g, l = f.f_globals, (f.f_locals if l is None else l)
    if isinstance(code, str):
        tree = Python2().visit(ast.parse('(%s\n)' % syntax(code.strip().encode('utf-8', 'surrogateescape')).rstrip('\n'), '<string>', 'eval'))
        code = compile(ast.fix_missing_locations(tree), '<string>', 'eval')
    return eval(code, prepare(g), g if l is None else l)


def input_(prompt=''):
    return builtins.input(prompt)


def reload_(m):
    return importlib.reload(m)


pending = {}  # id of a file -> what `print x,` left: a space before the next text


def print_(*a, file=None, sep=' ', end='\n'):
    out = sys.stdout if file is None else file
    if out is None:  # No console in a Windows application
        return
    text = sep.join(str(v) for v in a)
    owner = isinstance(out, File)
    if a and (out.softspace if owner else pending.pop(id(out), False)):
        text = ' ' + text
    comma = end == ' '
    if not comma:
        text += end
    try:
        out.write(text)
    except UnicodeEncodeError:
        out.write(text.encode('ascii', 'backslashreplace').decode())
    except (ValueError, OSError):
        return
    if owner:
        out.softspace = int(comma and not text.endswith('\n'))
    elif comma and not text.endswith('\n'):
        pending[id(out)] = True
    else:
        pending.pop(id(out), None)


# ---- Methods that changed ---------------------------------------------------------------------------------

VIEWS = (type({}.keys()), type({}.values()), type({}.items()))


def py2list_(v):
    """x.keys(), x.values(), x.items()"""
    return list(v) if isinstance(v, VIEWS) or type(v).__name__ in ('odict_keys', 'odict_values', 'odict_items', 'KeysView', 'ValuesView', 'ItemsView') else v


def py2iter_(o, name):
    """x.iteritems()..."""
    f = getattr(o, name, None)
    return f() if f is not None else iter(getattr(o, name[4:])())


def py2view_(o, name):
    f = getattr(o, name, None)
    return f() if f is not None else getattr(o, name[4:])()


def py2has_key_(o, k):
    f = getattr(o, 'has_key', None)
    return f(k) if f is not None else k in o


def py2next_(o):
    f = getattr(o, 'next', None)
    return f() if f is not None else next(o)


GONE = {
    'has_key': (dict, lambda o: lambda k: k in o), 'iteritems': (dict, lambda o: lambda: iter(o.items())), 'iterkeys': (dict, lambda o: lambda: iter(o)), 'itervalues': (dict, lambda o: lambda: iter(o.values())),
    'viewitems': (dict, lambda o: o.items), 'viewkeys': (dict, lambda o: o.keys), 'viewvalues': (dict, lambda o: o.values), 'decode': (str, lambda o: lambda *a: decode(o, *a)), 'next': (object, lambda o: o.__next__),
    'func_name': (types.FunctionType, lambda o: o.__name__), 'func_code': (types.FunctionType, lambda o: o.__code__), 'im_self': (types.MethodType, lambda o: o.__self__), 'im_func': (types.MethodType, lambda o: o.__func__),
}


def getattr_(o, name, *default):
    """The methods that Python 3 removed are still there for who asks."""
    try:
        return getattr(o, name)
    except AttributeError:
        kind, make = GONE.get(name, (None, None))
        if kind and isinstance(o, kind) and (name != 'next' or hasattr(o, '__next__')):
            return make(o)
        if default:
            return default[0]
        raise


def hasattr_(o, name):
    kind = GONE.get(name)
    return hasattr(o, name) or bool(kind and isinstance(o, kind[0]) and (name != 'next' or hasattr(o, '__next__')))


def py2sort_(o, *a, **k):
    return sort(o, *a, **k) if type(o) is list else o.sort(*a, **k)


CODECS = {'hex', 'base64', 'zlib', 'bz2', 'quopri', 'uu', 'hex_codec', 'base64_codec', 'zlib_codec', 'bz2_codec'}


def decode(s, encoding='ascii', errors='strict'):
    import codecs
    if encoding.lower() in CODECS:
        return to_str(codecs.decode(to_bytes(s), encoding))
    if encoding.lower().replace('-', '_') in ('string_escape', 'unicode_escape'):
        return to_str(to_bytes(s)).encode('latin-1').decode('unicode_escape')
    if isinstance(s, str) and any(c > '\xff' for c in s):
        return s
    return to_bytes(s).decode(encoding, errors)


def encode(s, encoding='ascii', errors='strict'):
    import codecs
    if encoding.lower() in CODECS:
        return to_str(codecs.encode(to_bytes(s), encoding))
    return to_str(s.encode(encoding, errors))


def py2decode_(o, *a, **k):
    return decode(o, *a, **k) if isinstance(o, (str, bytes)) else o.decode(*a, **k)


def py2encode_(o, *a, **k):
    return encode(o, *a, **k) if isinstance(o, str) else o.encode(*a, **k)


def py2translate_(o, table, *delete):
    if not isinstance(o, str):
        return o.translate(table, *delete)
    if delete:
        o = ''.join(c for c in o if c not in delete[0])
    if table is None:
        return o
    return ''.join(table[ord(c)] if ord(c) < len(table) else c for c in o) if isinstance(table, str) else o.translate(table)


# ---- Classes ----------------------------------------------------------------------------------------------


def build_class(f, name, *bases, **kw):
    """A class statement: the special methods Python 3 renamed or dropped."""
    seen = {}

    def body(*a):
        r = f(*a)
        return r
    body = f
    cls = None
    meta = None
    if 'metaclass' not in kw:
        # __metaclass__ is only known once the body has run
        for b in bases:
            meta = b.__dict__.get('__metaclass__') if isinstance(b, type) else None
        if '__metaclass__' in f.__code__.co_names:
            probe = builtins.__build_class__(f, name)
            meta = probe.__dict__.get('__metaclass__')
            if isinstance(meta, staticmethod):
                meta = meta.__func__
    if meta is not None and isinstance(meta, type):
        kw['metaclass'] = meta
    try:
        cls = builtins.__build_class__(body, name, *bases, **kw)
    except TypeError as e:
        if 'MRO' not in str(e) and 'method resolution' not in str(e):
            raise
        # Old style classes looked depth first: a base already covered by another one is left out
        kept = tuple(b for b in bases if not any(o is not b and issubclass(o, b) for o in bases))
        cls = builtins.__build_class__(body, name, *kept, **kw)
    if isinstance(cls, type):
        d = cls.__dict__
        for old, new in (('next', '__next__'), ('__nonzero__', '__bool__'), ('__div__', '__truediv__'), ('__rdiv__', '__rtruediv__'), ('__idiv__', '__itruediv__'), ('__unicode__', '__str__')):
            if old in d and new not in d and (old != 'next' or '__iter__' in dir(cls)):
                seen[new] = d[old]
        if '__getslice__' in d or '__setslice__' in d:
            _slices(cls, d, seen)
        if '__cmp__' in d:
            for n, op in (('__lt__', operator.lt), ('__gt__', operator.gt), ('__le__', operator.le), ('__ge__', operator.ge), ('__eq__', operator.eq), ('__ne__', operator.ne)):
                if n not in d:
                    seen[n] = (lambda op: lambda self, o: op(self.__cmp__(o), 0))(op)
        if ('__eq__' in d or '__cmp__' in d) and d.get('__hash__') is None:
            seen['__hash__'] = object.__hash__
        if '__eq__' in d and '__ne__' not in d and '__cmp__' not in d:
            seen['__ne__'] = object.__ne__
        for k, v in seen.items():
            try:
                setattr(cls, k, v)
            except (AttributeError, TypeError):
                pass
    return cls


def _slices(cls, d, seen):
    def limits(self, s):
        return (0 if s.start is None else s.start, sys.maxsize if s.stop is None else s.stop)
    if '__getslice__' in d:
        get, getslice = getattr(cls, '__getitem__', None), d['__getslice__']
        seen['__getitem__'] = lambda self, i: getslice(self, *limits(self, i)) if isinstance(i, slice) and i.step is None else get(self, i)
    if '__setslice__' in d:
        set_, setslice = getattr(cls, '__setitem__', None), d['__setslice__']
        seen['__setitem__'] = lambda self, i, v: setslice(self, *limits(self, i), v) if isinstance(i, slice) and i.step is None else set_(self, i, v)


# ---- Modules ----------------------------------------------------------------------------------------------


def extend(real, **more):
    """A module as Python 2 knew it: the one of Python 3, and what is given here."""
    m = types.ModuleType(real.__name__, real.__doc__)

    class Module(types.ModuleType):
        def __getattr__(self, n):
            return getattr(real, n)

        def __setattr__(self, n, v):
            types.ModuleType.__setattr__(self, n, v)
            if not n.startswith('__'):
                setattr(real, n, v)
    m.__dict__.update({k: v for k, v in real.__dict__.items() if not (k.startswith('__') and k != '__file__')})
    m.__dict__.update(more)
    if '__all__' in real.__dict__:
        m.__dict__['__all__'] = [n for n in dict.fromkeys([*real.__all__, *more]) if not n.startswith('_')]
    m.__class__ = Module
    return m


def new(name, **content):
    m = types.ModuleType(name)
    m.__dict__.update(content)
    return m


def real(name):
    return importlib.import_module(name)


def m_struct():
    s = real('struct')

    def values(a):
        return [to_bytes(v) if isinstance(v, str) else v for v in a]

    def whole(fmt, a):
        # A float was accepted for an integer
        try:
            return s.pack(fmt, *a)
        except s.error:
            return s.pack(fmt, *[int(v) if isinstance(v, float) else v for v in a])

    class Struct(s.Struct):
        def pack(self, *a): return to_str(whole(self.format, values(a)))
        def unpack(self, b): return tuple(to_str(v) for v in super().unpack(to_bytes(b)))
        def unpack_from(self, b, offset=0): return tuple(to_str(v) for v in super().unpack_from(to_bytes(b), offset))
    return extend(s, Struct=Struct, pack=lambda f, *a: to_str(whole(f, values(a))),
                  unpack=lambda f, b: tuple(to_str(v) for v in s.unpack(f, to_bytes(b))),
                  unpack_from=lambda f, b, offset=0: tuple(to_str(v) for v in s.unpack_from(f, to_bytes(b), offset)))


def m_stringio():
    class StringIO(io.StringIO):
        softspace = 0

        def __init__(self, s=''):
            super().__init__(to_str(s) if s is not None else '', newline='')

        def write(self, s):
            return super().write(to_str(s) if isinstance(s, (str, bytes, bytearray)) else str(s))

        def next(self):
            return next(self)
        # What Python 3 modules find when they are given one
        def readinto(self, b):
            d = to_bytes(self.read(len(b)))
            b[:len(d)] = d
            return len(d)
    return new('StringIO', StringIO=StringIO)


def m_pickle():
    p = real('pickle')

    class Bytes:
        """A Python 2 file seen by pickle."""
        def __init__(self, f): self.f = f
        def read(self, n=-1): return to_bytes(self.f.read(n))
        def readline(self): return to_bytes(self.f.readline())
        def write(self, b): return self.f.write(to_str(b))
    return extend(p, dumps=lambda o, protocol=0: to_str(p.dumps(o, min(protocol, 2) if protocol >= 0 else 2)), dump=lambda o, f, protocol=0: p.dump(o, Bytes(f), min(protocol, 2) if protocol >= 0 else 2),
                  loads=lambda s: p.loads(to_bytes(s), encoding='latin-1'), load=lambda f: p.load(Bytes(f), encoding='latin-1'))


def m_hashlib():
    h = real('hashlib')

    def wrap(name):
        def make(data=''):
            o = h.new(name, to_bytes(data))

            class Hash:
                update = staticmethod(lambda d: o.update(to_bytes(d)))
                digest = staticmethod(lambda: to_str(o.digest()))
                hexdigest = staticmethod(o.hexdigest)
            return Hash()
        return make
    return extend(h, new=lambda n, d='': wrap(n)(d), **{n: wrap(n) for n in ('md5', 'sha1', 'sha224', 'sha256', 'sha384', 'sha512')})


def m_string():
    s = real('string')
    more = dict(letters=s.ascii_letters, lowercase=s.ascii_lowercase, uppercase=s.ascii_uppercase, atoi=int, atol=int, atof=float,
                join=lambda l, sep=' ': sep.join(l), joinfields=lambda l, sep=' ': sep.join(l), splitfields=lambda v, *a: v.split(*a),
                maketrans=lambda a, b: ''.join(b[a.rindex(chr(i))] if chr(i) in a else chr(i) for i in range(256)),
                zfill=lambda v, w: (v if isinstance(v, str) else repr(v)).zfill(w), translate=lambda v, t, *d: py2translate_(v, t, *d))
    for n in 'capitalize center count expandtabs find index ljust lower lstrip replace rfind rindex rjust rstrip split strip swapcase upper'.split():
        more[n] = (lambda n: lambda v, *a: getattr(v, n)(*a))(n)
    return extend(s, **more)


def m_types():
    t = real('types')
    long_, unicode_ = BUILTINS['long'], BUILTINS['unicode']
    return extend(t, NoneType=type(None), BooleanType=bool, IntType=int, LongType=long_, FloatType=float, ComplexType=complex, StringType=str, UnicodeType=unicode_, StringTypes=(str, unicode_),
                  TupleType=tuple, ListType=list, DictType=dict, DictionaryType=dict, TypeType=type, ObjectType=object, ClassType=type, InstanceType=object, FileType=File, XRangeType=range, SliceType=slice, EllipsisType=type(Ellipsis),
                  UnboundMethodType=t.FunctionType)


def m_itertools():
    i = real('itertools')
    return extend(i, izip=zip, imap=map, ifilter=filter, ifilterfalse=i.filterfalse, izip_longest=i.zip_longest)


def m_math():
    m = real('math')
    return extend(m, floor=lambda x: float(m.floor(x)), ceil=lambda x: float(m.ceil(x)))


def m_operator():
    o = real('operator')
    return extend(o, div=py2div_, idiv=py2div_, isCallable=callable, sequenceIncludes=o.contains, repeat=o.mul, isSequenceType=lambda v: hasattr(v, '__getitem__') and not isinstance(v, dict), isMappingType=lambda v: isinstance(v, dict), isNumberType=lambda v: isinstance(v, (int, float)),
                  lt=py2lt_, gt=py2gt_, le=py2le_, ge=py2ge_)


def m_time():
    t = real('time')
    # What the host puts in place of the clock must be seen
    return extend(t, clock=lambda: t.perf_counter(), time=lambda: t.time(), sleep=lambda s: t.sleep(max(0, s)))


def m_os():
    o = real('os')

    def popen(cmd, mode='r', bufsize=-1):
        p = o.popen(cmd, 'w' if 'w' in mode else 'r')
        return p

    def absolute(p):
        return o.path.normpath(o.path.join(getcwd(), resolve(p)))

    def getcwd():
        return cwd or o.getcwd()

    def chdir(p):
        global cwd
        cwd = absolute(p)

    def listdir(p='.'):
        return o.listdir(resolve(p))

    def walk(top, *a, **k):
        base = resolve(top)
        for d, dirs, files in o.walk(base, *a, **k):
            yield top + d[len(base):], dirs, files
    path = extend(o.path, abspath=absolute, realpath=lambda p: o.path.realpath(absolute(p)), **paths(o.path, 'exists', 'lexists', 'isfile', 'isdir', 'islink', 'getsize', 'getmtime', 'getctime', 'getatime'))
    return extend(o, getcwdu=getcwd, getcwd=getcwd, chdir=chdir, listdir=listdir, walk=walk, path=path, popen=popen, errno=real('errno'), startfile=lambda *a: None,
                  **paths(o, 'stat', 'lstat', 'remove', 'unlink', 'rmdir', 'mkdir', 'makedirs', 'access', 'open', 'utime', 'chmod', 'scandir'), **paths(o, 'rename', 'renames', 'link', 'symlink', count=2))


def m_logging():
    l = real('logging')

    class FileHandler(l.Handler):
        """The log files of the games: the plugin writes them, all in one, at its own pace."""
        def __init__(self, filename='', *a, **k):
            super().__init__()
            self.baseFilename = resolve(filename)

        def emit(self, record):
            try:
                import vpxhost
                for line in self.format(record).split('\n'):
                    vpxhost.note(line)
            except Exception:
                self.handleError(record)

    def basicConfig(**k):
        if k.pop('filename', None):
            k.pop('filemode', None)
            k.pop('encoding', None)
            k.pop('stream', None)
            k['handlers'] = [FileHandler()]
        if 'stream' in k and isinstance(k['stream'], File):
            del k['stream']
        l.basicConfig(**k)
    return extend(l, FileHandler=FileHandler, basicConfig=basicConfig, warn=l.warning)


def m_bz2():
    b = real('bz2')
    return extend(b, compress=text_borders(b.compress), decompress=text_borders(b.decompress), BZ2File=lambda name, mode='r', *a, **k: Wrapped(b.BZ2File(resolve(name), mode.replace('U', '').replace('b', ''), *a, **k)))


def m_glob():
    g = real('glob')

    def find(pattern):
        if os.path.isabs(pattern) or pattern[:1] in ('/', '\\') or not cwd:
            return g.glob(resolve(pattern))
        pattern = pattern.replace('\\', '/') if os.sep == '/' else pattern
        prefix = './' if pattern.startswith('./') else ''
        return [prefix + f for f in g.glob(pattern[len(prefix):], root_dir=cwd)]
    return extend(g, glob=find, iglob=lambda p: iter(find(p)))


def m_shutil():
    s = real('shutil')
    return extend(s, **paths(s, 'copy', 'copy2', 'copyfile', 'copytree', 'move', 'copymode', 'copystat', count=2), **paths(s, 'rmtree'))


def m_pil():
    """The parts of PIL a game uses, with its paths."""
    i = real('PIL.Image')
    image = extend(i, fromstring=lambda mode, size, data, *a: i.frombytes(mode, size, to_bytes(data), *a), **paths(i, 'open'))
    if not hasattr(i.Image, 'tostring'):
        i.Image.tostring = lambda self, *a: to_str(self.tobytes(*a))
        i.Image.fromstring = lambda self, data, *a: self.frombytes(to_bytes(data), *a)
    return new('PIL', Image=image)


def m_sys():
    s = real('sys')
    m = extend(s, maxint=s.maxsize, exc_clear=lambda: None, setdefaultencoding=lambda e: None, getrefcount=getattr(s, 'getrefcount', lambda o: 1))
    kind = type(m)

    class Sys(kind):
        def __getattr__(self, n):
            if n in ('exc_type', 'exc_value', 'exc_traceback'):
                return s.exc_info()[('exc_type', 'exc_value', 'exc_traceback').index(n)]
            return getattr(s, n)
    # stdout, path, modules, argv... are those of the moment
    for n in ('stdout', 'stderr', 'stdin', 'argv', 'last_value'):
        m.__dict__.pop(n, None)
    m.__class__ = Sys
    return m


def m_random():
    r = real('random')

    def whole(f):
        return lambda *a: f(*[int(v) if isinstance(v, float) else v for v in a])

    def choice(l):
        return r.choice(l if hasattr(l, '__getitem__') else list(l))
    return extend(r, randint=whole(r.randint), randrange=whole(r.randrange), choice=choice, sample=lambda p, k: r.sample(list(p) if isinstance(p, (set, frozenset)) else p, k), jumpahead=lambda n: None)


def m_yaml():
    y = real('yaml')

    def source(s):
        if isinstance(s, (File, io.StringIO)):
            s = s.read()
        if isinstance(s, str) and any(c > '\x7f' for c in s):
            try:
                return s.encode('latin-1').decode('utf-8')
            except UnicodeError:
                return ''.join(c if c >= '\xa0' or c < '\x7f' else '?' for c in s)
        return s

    def dump(data, stream=None, Dumper=y.Dumper, **k):
        k.setdefault('sort_keys', True)
        k.setdefault('default_flow_style', None)
        r = y.dump(data, None, Dumper, **k)
        return r if stream is None else stream.write(r)
    return extend(y, load=lambda s, Loader=y.UnsafeLoader: y.load(source(s), y.UnsafeLoader if Loader is y.Loader else Loader), load_all=lambda s, Loader=y.UnsafeLoader: y.load_all(source(s), Loader),
                  safe_load=lambda s: y.safe_load(source(s)), dump=dump)


def m_urllib():
    p, r, e = real('urllib.parse'), real('urllib.request'), real('urllib.error')
    return new('urllib', quote=p.quote, quote_plus=p.quote_plus, unquote=p.unquote, unquote_plus=p.unquote_plus, urlencode=p.urlencode, urlopen=r.urlopen, urlretrieve=r.urlretrieve,
               pathname2url=r.pathname2url, url2pathname=r.url2pathname, parse=p, request=r, error=e)


def m_urllib2():
    r, e = real('urllib.request'), real('urllib.error')
    return new('urllib2', **{n: getattr(r, n) for n in dir(r) if not n.startswith('_')}, HTTPError=e.HTTPError, URLError=e.URLError)


def m_thread():
    t = real('_thread')
    return extend(t, start_new=t.start_new_thread, allocate=t.allocate_lock)


def m_threading():
    t = real('threading')
    if not hasattr(t.Thread, 'isAlive'):
        t.Thread.isAlive = t.Thread.is_alive
    return extend(t, _sleep=real('time').sleep, currentThread=t.current_thread, activeCount=t.active_count)


def m_configparser():
    c = real('configparser')

    class ConfigParser(c.RawConfigParser):
        def __init__(self, defaults=None, *a, **k): super().__init__(defaults, *a, strict=False, interpolation=c.BasicInterpolation(), **k)
        def readfp(self, f, name=None): self.read_file(f, name)
        def set(self, section, option, value=None): super().set(section, option, value if value is None or isinstance(value, str) else str(value))

    class RawConfigParser(ConfigParser):
        def __init__(self, defaults=None, *a, **k): c.RawConfigParser.__init__(self, defaults, *a, strict=False, **k)
    return extend(c, ConfigParser=ConfigParser, SafeConfigParser=ConfigParser, RawConfigParser=RawConfigParser)


def m_inspect():
    i = real('inspect')

    def getargspec(f):
        s = i.getfullargspec(f)
        return new('ArgSpec', args=s.args, varargs=s.varargs, keywords=s.varkw, defaults=s.defaults)
    return extend(i, getargspec=getargspec)


def m_array():
    a = real('array')

    class array(a.array):
        def __new__(cls, code, init=()):
            chars = code == 'c'
            o = super().__new__(cls, 'B' if chars else code, to_bytes(init) if isinstance(init, str) else init)
            return o
        def tostring(self): return to_str(self.tobytes())
        def fromstring(self, s): self.frombytes(to_bytes(s))
    return extend(a, array=array)


def m_imp():
    def load_source(name, path, f=None):
        spec = importlib.util.spec_from_file_location(name, path, loader=Loader(path))
        m = importlib.util.module_from_spec(spec)
        sys.modules[name] = m
        spec.loader.exec_module(m)
        return m

    def find_module(name, path=None):
        for d in path or sys.path:
            f = os.path.join(d, name)
            if os.path.isdir(f):
                return None, f, ('', '', 5)
            if os.path.isfile(f + '.py'):
                return File(f + '.py'), f + '.py', ('.py', 'U', 1)
        raise ImportError('No module named ' + name)
    return new('imp', load_source=load_source, find_module=find_module, load_module=lambda name, f, path, desc: load_source(name, os.path.join(path, '__init__.py') if desc[2] == 5 else path), reload=importlib.reload,
               new_module=types.ModuleType, PY_SOURCE=1, PY_COMPILED=2, C_EXTENSION=3, PKG_DIRECTORY=5, acquire_lock=lambda: None, release_lock=lambda: None)


def m_locale():
    l = real('locale')
    return extend(l, format=lambda f, v, grouping=False, monetary=False: l.format_string(f, v, grouping, monetary))


def m_distutils():
    import shutil

    def copy_tree(a, b, *_, **k):
        shutil.copytree(a, b, dirs_exist_ok=True)

    def version(s):
        class Version:
            def __init__(self, v=s): self.vstring = str(v); self.version = [int(p) if p.isdigit() else p for p in self.vstring.replace('-', '.').split('.')]
            def __cmp__(self, o): return cmp(self.version, version(o).version if isinstance(o, str) else o.version)
            __lt__, __gt__, __le__, __ge__, __eq__ = (lambda op: lambda a, b: op(a.__cmp__(b), 0))(operator.lt), (lambda op: lambda a, b: op(a.__cmp__(b), 0))(operator.gt), (lambda op: lambda a, b: op(a.__cmp__(b), 0))(operator.le), (lambda op: lambda a, b: op(a.__cmp__(b), 0))(operator.ge), (lambda op: lambda a, b: op(a.__cmp__(b), 0))(operator.eq)
            __hash__ = object.__hash__
            def __str__(self): return self.vstring
        return Version()
    return new('distutils', dir_util=new('distutils.dir_util', copy_tree=copy_tree, mkpath=lambda p, *a: os.makedirs(p, exist_ok=True), remove_tree=lambda p, *a: shutil.rmtree(p)),
               file_util=new('distutils.file_util', copy_file=lambda a, b, *c: shutil.copy2(a, b)), version=new('distutils.version', LooseVersion=version, StrictVersion=version))


def m_collections():
    c = real('collections')
    abc = real('collections.abc')
    return extend(c, **{n: getattr(abc, n) for n in abc.__all__})


def m_json():
    j = real('json')

    def utf8(s):
        s = s.read() if hasattr(s, 'read') else s
        try:
            return to_bytes(s).decode('utf-8') if isinstance(s, str) and not any(c > '\xff' for c in s) else s
        except UnicodeError:
            return s
    return extend(j, load=lambda f, **k: j.loads(utf8(f), **{a: b for a, b in k.items() if a != 'encoding'}), loads=lambda s, **k: j.loads(utf8(s), **{a: b for a, b in k.items() if a != 'encoding'}))


def m_socket():
    s = real('socket')

    class Socket(s.socket):
        def send(self, d, *a): return super().send(to_bytes(d), *a)
        def sendall(self, d, *a): return super().sendall(to_bytes(d), *a)
        def sendto(self, d, *a): return super().sendto(to_bytes(d), *a)
        def recv(self, *a): return to_str(super().recv(*a))

        def recvfrom(self, *a):
            d, o = super().recvfrom(*a)
            return to_str(d), o

    def gethostbyname(name):
        try:
            return s.gethostbyname(name)
        except OSError:
            return '127.0.0.1'  # A computer without a network
    return extend(s, socket=Socket, gethostbyname=gethostbyname)


def m_subprocess():
    s = real('subprocess')
    return extend(s, check_output=lambda *a, **k: to_str(s.check_output(*a, **k)))


def m_serial():
    """Serial ports: the lights and the displays that some authors added to their own machine."""
    class SerialException(IOError):
        pass

    class Serial:
        def __init__(self, port=None, *a, **k): self.port, self.is_open = port, True
        def write(self, data): return len(data)
        def read(self, n=1): return ''
        def readline(self): return ''
        def inWaiting(self): return 0
        def isOpen(self): return self.is_open
        def close(self): self.is_open = False
        def __getattr__(self, n): return lambda *a, **k: None
    m = new('serial', Serial=Serial, SerialException=SerialException, PARITY_NONE='N', EIGHTBITS=8, STOPBITS_ONE=1)
    m.serialutil = m
    return m


def m_cv2():
    """Films, that the HD games play with OpenCV: black here, with the right length."""
    class Picture:
        def __init__(self, w, h): self.shape, self.w, self.h = (h, w, 3), w, h
        def tostring(self): return '\0' * (self.w * self.h * 3)
        tobytes = tostring

    class VideoCapture:
        def __init__(self, name): self.at, self.name = 0, name
        def isOpened(self): return True
        def get(self, prop): return {1: self.at, 3: 16.0, 4: 16.0, 5: 30.0, 7: 30.0}.get(prop, 0.0)
        def release(self): pass

        def set(self, prop, value):
            if prop == 1:
                self.at = value

        def read(self):
            self.at += 1
            return True, Picture(16, 16)
    return new('cv2', VideoCapture=VideoCapture, cvtColor=lambda p, c: p, COLOR_BGR2RGB=4, CAP_PROP_POS_FRAMES=1, CAP_PROP_FRAME_WIDTH=3, CAP_PROP_FRAME_HEIGHT=4, CAP_PROP_FPS=5, CAP_PROP_FRAME_COUNT=7, __version__='4.0')


def m_osc():
    """Remote control of a game over the network: nobody at the other end."""
    class OSCServer:
        def __init__(self, *a, **k): self.running = False
        def __getattr__(self, n): return lambda *a, **k: None

    class OSCMessage(list):
        def setAddress(self, a): self.address = a

    class OSCClientError(Exception):
        pass
    return new('OSC', OSCServer=OSCServer, ThreadingOSCServer=OSCServer, OSCClient=OSCServer, OSCMessage=OSCMessage, OSCClientError=OSCClientError)


def m_commands():
    s = real('subprocess')
    return new('commands', getoutput=s.getoutput, getstatusoutput=s.getstatusoutput)


def borders(name, *functions, **renamed):
    def f():
        m = real(name)
        return extend(m, **{n: text_borders(getattr(m, n)) for n in functions if hasattr(m, n)}, **{n: text_borders(getattr(m, o)) for n, o in renamed.items()})
    return f


MODULES = {
    'struct': m_struct, 'StringIO': m_stringio, 'cStringIO': m_stringio, 'pickle': m_pickle, 'cPickle': m_pickle, 'hashlib': m_hashlib, 'string': m_string, 'types': m_types, 'itertools': m_itertools,
    'math': m_math, 'operator': m_operator, 'time': m_time, 'os': m_os, 'sys': m_sys, 'random': m_random, 'yaml': m_yaml, 'urllib': m_urllib, 'urllib2': m_urllib2, 'thread': m_thread, 'threading': m_threading, 'ConfigParser': m_configparser, 'inspect': m_inspect,
    'array': m_array, 'imp': m_imp, 'locale': m_locale, 'distutils': m_distutils, 'collections': m_collections, 'json': m_json, 'simplejson': m_json, 'socket': m_socket, 'subprocess': m_subprocess, 'commands': m_commands,
    'binascii': borders('binascii', 'hexlify', 'unhexlify', 'a2b_hex', 'b2a_hex', 'crc32', 'a2b_base64', 'b2a_base64'),
    'base64': borders('base64', 'b64encode', 'b64decode', 'standard_b64encode', 'standard_b64decode', encodestring='encodebytes', decodestring='decodebytes'),
    'zlib': borders('zlib', 'compress', 'decompress', 'crc32', 'adler32'),
    'logging': m_logging, 'bz2': m_bz2, 'glob': m_glob, 'shutil': m_shutil, 'PIL': m_pil, 'zipfile': lambda: extend(real('zipfile'), ZipFile=lambda f, *a, **k: real('zipfile').ZipFile(resolve(f), *a, **k)),
    'sqlite3': lambda: extend(real('sqlite3'), connect=lambda f, *a, **k: real('sqlite3').connect(f if f == ':memory:' else resolve(f), *a, **k), Binary=to_bytes),
    'Queue': lambda: extend(real('queue')), 'urlparse': lambda: extend(real('urllib.parse')), 'httplib': lambda: extend(real('http.client')), 'HTMLParser': lambda: extend(real('html.parser')),
    'BaseHTTPServer': lambda: extend(real('http.server')), 'SimpleHTTPServer': lambda: extend(real('http.server')), 'SocketServer': lambda: extend(real('socketserver')), 'cookielib': lambda: extend(real('http.cookiejar')),
    'copy_reg': lambda: extend(real('copyreg')), '__builtin__': lambda: new('__builtin__', **BUILTINS), 'exceptions': lambda: new('exceptions', **{n: v for n, v in vars(builtins).items() if isinstance(v, type) and issubclass(v, BaseException)}, StandardError=Exception),
    'md5': lambda: new('md5', new=shim('hashlib').md5, md5=shim('hashlib').md5), 'sha': lambda: new('sha', new=shim('hashlib').sha1, sha=shim('hashlib').sha1),
    'sets': lambda: new('sets', Set=set, ImmutableSet=frozenset), 'fractions': lambda: extend(real('fractions'), gcd=math.gcd), 'Image': lambda: shim('PIL').Image, 'ImageDraw': lambda: real('PIL.ImageDraw'),
    'dummy_thread': m_thread, 'serial': m_serial, 'cv2': m_cv2, 'OSC': m_osc, 'pkg_resources': lambda: new('pkg_resources', parse_version=lambda v: [int(p) for p in re.findall(r'\d+', v)]), 'user': lambda: new('user'), 'new': lambda: new('new', instancemethod=lambda f, o, c=None: types.MethodType(f, o) if o is not None else f, classobj=type, module=types.ModuleType),
}
_shims = {}


def shim(name):
    if name not in _shims:
        _shims[name] = MODULES[name]()
        _shims[name].__dict__['__name__'] = name
    return _shims[name]


def import_(name, globals=None, locals=None, fromlist=(), level=0):
    """The import statement of a Python 2 module."""
    if level == 0:
        package = (globals or {}).get('__package__') or ''
        if package:
            # A module of the same folder comes first
            first = name.partition('.')[0]
            home = sys.modules.get(package)
            for d in getattr(home, '__path__', ()):
                if os.path.isfile(os.path.join(d, first + '.py')) or os.path.isfile(os.path.join(d, first, '__init__.py')):
                    return relative(package, name, fromlist)
        first, _, rest = name.partition('.')
        if first in MODULES and not Finder.own(first):
            m = shim(first)
            if fromlist and rest:
                for part in rest.split('.'):
                    m = getattr(m, part)
            elif rest and not hasattr(m, rest.partition('.')[0]):
                setattr(m, rest.partition('.')[0], real(first + '.' + rest.partition('.')[0]))
            if fromlist:
                for n in fromlist:
                    if n != '*' and not hasattr(m, n):
                        try:
                            m.__dict__[n] = real('%s.%s' % (m.__name__, n))
                        except ImportError:
                            pass
            return m
    return builtins.__import__(name, globals, locals, fromlist or (), level)


def relative(package, name, fromlist):
    m = importlib.import_module(package + '.' + name)
    if not fromlist:
        return sys.modules[package + '.' + name.partition('.')[0]]
    for n in fromlist:
        if n != '*' and not hasattr(m, n):
            try:
                importlib.import_module('%s.%s' % (m.__name__, n))
            except ImportError:
                pass
    return m


# ---- The tree: what cannot be done from outside ------------------------------------------------------------

ATTRIBUTES = {'func_name': '__name__', 'func_code': '__code__', 'func_defaults': '__defaults__', 'func_globals': '__globals__', 'func_dict': '__dict__', 'func_doc': '__doc__', 'im_func': '__func__', 'im_self': '__self__'}
COMPARE = {ast.Lt: 'py2lt_', ast.Gt: 'py2gt_', ast.LtE: 'py2le_', ast.GtE: 'py2ge_'}


def call(name, *args):
    return ast.Call(ast.Name(name, ast.Load()), list(args), [])


class Python2(ast.NodeTransformer):
    def __init__(self, true_division=False):
        self.true_division, self.n = true_division, 0

    def visit_BinOp(self, n):
        self.generic_visit(n)
        if isinstance(n.op, ast.Div) and not self.true_division and not (isinstance(n.right, ast.Constant) and isinstance(n.right.value, float)):
            return ast.copy_location(call('py2div_', n.left, n.right), n)
        return n

    def visit_AugAssign(self, n):
        self.generic_visit(n)
        if not isinstance(n.op, ast.Div) or self.true_division or (isinstance(n.value, ast.Constant) and isinstance(n.value.value, float)):
            return n
        # a[f()] /= 2 runs f() once
        before, target = [], n.target

        def once(v):
            if isinstance(v, (ast.Name, ast.Constant)):
                return v
            self.n += 1
            name = 'py2t%d_' % self.n
            before.append(ast.copy_location(ast.Assign([ast.Name(name, ast.Store())], v), n))
            return ast.Name(name, ast.Load())
        if isinstance(target, ast.Attribute):
            target.value = once(target.value)
            load = ast.Attribute(target.value, target.attr, ast.Load())
        elif isinstance(target, ast.Subscript):
            target.value = once(target.value)
            if not isinstance(target.slice, ast.Slice):
                target.slice = once(target.slice)
            load = ast.Subscript(target.value, target.slice, ast.Load())
        else:
            load = ast.Name(target.id, ast.Load())
        return before + [ast.copy_location(ast.Assign([target], call('py2div_', load, n.value)), n)]

    def visit_Compare(self, n):
        self.generic_visit(n)
        if len(n.ops) == 1:
            name = COMPARE.get(type(n.ops[0]))
            return ast.copy_location(call(name, n.left, n.comparators[0]), n) if name else n
        if not any(type(o) in COMPARE for o in n.ops):
            return n
        # a < b < c: b runs once
        parts, left = [], n.left
        for i, (op, right) in enumerate(zip(n.ops, n.comparators)):
            store = right
            if i + 1 < len(n.ops) and not isinstance(right, (ast.Name, ast.Constant)):
                if self.scopes and self.scopes[-1]:  # := is not allowed there
                    return n
                self.n += 1
                store, right = ast.NamedExpr(ast.Name('py2t%d_' % self.n, ast.Store()), right), ast.Name('py2t%d_' % self.n, ast.Load())
            name = COMPARE.get(type(op))
            parts.append(call(name, left, store) if name else ast.Compare(left, [op], [store]))
            left = right
        return ast.copy_location(ast.BoolOp(ast.And(), parts), n)

    def visit_Attribute(self, n):
        self.generic_visit(n)
        n.attr = ATTRIBUTES.get(n.attr, n.attr)
        return n

    def visit_Call(self, n):
        self.generic_visit(n)
        if not isinstance(n.func, ast.Attribute):
            return n
        a, o, none = n.func.attr, n.func.value, not n.args and not n.keywords
        r = None
        if none and a in ('keys', 'values', 'items'):
            r = call('py2list_', n)
        elif none and a in ('iterkeys', 'itervalues', 'iteritems'):
            r = call('py2iter_', o, ast.Constant(a))
        elif none and a in ('viewkeys', 'viewvalues', 'viewitems'):
            r = call('py2view_', o, ast.Constant(a))
        elif none and a == 'next':
            r = call('py2next_', o)
        elif a == 'has_key' and len(n.args) == 1 and not n.keywords:
            r = call('py2has_key_', o, n.args[0])
        elif a in ('sort', 'encode', 'decode', 'translate') and not isinstance(o, ast.Name | ast.Constant) or a in ('sort', 'encode', 'decode', 'translate'):
            r = ast.Call(ast.Name('py2%s_' % a, ast.Load()), [o] + n.args, n.keywords)
        return ast.copy_location(r, n) if r is not None else n

    def visit_ExceptHandler(self, n):
        self.generic_visit(n)
        if n.name:
            # The variable stays after the block
            name, n.name = n.name, 'py2e_'
            n.body.insert(0, ast.copy_location(ast.Assign([ast.Name(name, ast.Store())], ast.Name('py2e_', ast.Load())), n.body[0]))
        return n

    # ---- [x for x in l] leaves x behind, when something looks at it afterwards

    scopes = ()

    def scope(self, n, is_class):
        self.scopes = (*self.scopes, is_class)
        leaks = () if is_class else self.leaking(n)
        if leaks:
            Leak(leaks).run(n)
        self.generic_visit(n)
        self.scopes = self.scopes[:-1]
        return n

    def visit_Module(self, n): return self.scope(n, False)
    def visit_FunctionDef(self, n): return self.scope(n, False)
    def visit_ClassDef(self, n): return self.scope(n, True)

    @staticmethod
    def leaking(scope):
        """The names a list comprehension gives and that are read outside of any comprehension of this scope."""
        given, read, stored = set(), set(), set()

        def walk(n, inside):
            if isinstance(n, (ast.FunctionDef, ast.ClassDef, ast.Lambda)) and n is not scope:
                for c in ast.walk(n):  # A nested function can read it
                    if isinstance(c, ast.Name) and isinstance(c.ctx, ast.Load) and not isinstance(n, ast.ClassDef):
                        nested.add(c.id)
                return
            if isinstance(n, ast.ListComp):
                for g in n.generators:
                    given.update(t.id for t in ast.walk(g.target) if isinstance(t, ast.Name))
                inside = inside | given
            elif isinstance(n, (ast.GeneratorExp, ast.SetComp, ast.DictComp)):
                inside = inside | {t.id for g in n.generators for t in ast.walk(g.target) if isinstance(t, ast.Name)}
            elif isinstance(n, ast.Name) and n.id not in inside:
                (read if isinstance(n.ctx, ast.Load) else stored).add(n.id)
            for c in ast.iter_child_nodes(n):
                walk(c, inside)
        nested = set()
        walk(scope, frozenset())
        return given & read


class Leak(ast.NodeTransformer):
    """[f(x) for x in l] -> [f(x) for y in l if ((x := y),)]"""
    def __init__(self, names): self.names = names

    def run(self, scope):
        for f, v in ast.iter_fields(scope):
            if isinstance(v, list):
                setattr(scope, f, [self.visit(c) if isinstance(c, ast.AST) else c for c in v])

    def visit_FunctionDef(self, n): return n
    def visit_ClassDef(self, n): return n
    def visit_Lambda(self, n): return n
    def visit_GeneratorExp(self, n): return n
    visit_SetComp = visit_DictComp = visit_GeneratorExp

    def visit_ListComp(self, n):
        self.generic_visit(n)
        bound = {t.id for g in n.generators for t in ast.walk(g.target) if isinstance(t, ast.Name)}
        for g in n.generators:
            names = [t for t in ast.walk(g.target) if isinstance(t, ast.Name) and t.id in self.names and t.id in bound]
            for t in names:
                name, t.id = t.id, 'py2l_' + t.id
                keep = ast.NamedExpr(ast.Name(name, ast.Store()), ast.Name(t.id, ast.Load()))
                g.ifs.insert(0, ast.copy_location(ast.Tuple([keep], ast.Load()), n))
        return n


# ---- Which Python? ----------------------------------------------------------------------------------------

MARK = '# vpx-pyprocgame: Python 3 syntax, Python 2 behaviour'
OLD_NAMES = {'xrange', 'unicode', 'basestring', 'raw_input', 'unichr', 'execfile', 'long', 'reduce', 'cmp', 'file', 'apply', 'coerce'}
OLD_METHODS = {'has_key', 'iteritems', 'iterkeys', 'itervalues', 'func_name', 'func_code', 'im_self', 'im_func'}
OLD_MODULES = {'StringIO', 'cStringIO', 'Queue', 'cPickle', 'ConfigParser', 'urllib2', 'thread', '__builtin__', 'commands', 'Image'}
answers = {}  # folder -> 2 or 3, for the files that could be either


def dialect(text):
    """2 or 3 when a source can only be one of them, 1 when it is Python 3 that behaves like 2, 0 when nothing tells."""
    if MARK in text[:400]:
        return 1
    try:
        with warnings.catch_warnings():
            warnings.simplefilter('ignore')
            tree = ast.parse(text)
    except (SyntaxError, ValueError):
        return 2
    new = old = False
    bound = {n.id for n in ast.walk(tree) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)} | {n.name for n in ast.walk(tree) if isinstance(n, (ast.FunctionDef, ast.ClassDef))} | {a.arg for n in ast.walk(tree) if isinstance(n, ast.arguments) for a in n.args}
    for n in ast.walk(tree):
        if isinstance(n, (ast.JoinedStr, ast.AnnAssign, ast.Nonlocal, ast.NamedExpr, ast.AsyncFunctionDef, ast.Await, ast.YieldFrom, ast.Match, ast.Starred)) and not (isinstance(n, ast.Starred) and isinstance(n.ctx, ast.Load)):
            new = True
        elif isinstance(n, ast.arguments) and (n.kwonlyargs or n.posonlyargs or any(a.annotation for a in n.args)):
            new = True
        elif isinstance(n, ast.FunctionDef) and n.returns is not None:
            new = True
        elif isinstance(n, ast.Raise) and n.cause is not None:
            new = True
        elif isinstance(n, ast.Call) and isinstance(n.func, ast.Name) and (n.func.id == 'super' and not n.args or n.func.id == 'print' and n.keywords):
            new = True
        elif isinstance(n, ast.Name) and isinstance(n.ctx, ast.Load) and n.id in OLD_NAMES and n.id not in bound:
            old = True
        elif isinstance(n, ast.Attribute) and n.attr in OLD_METHODS:
            old = True
        elif isinstance(n, ast.Import) and any(a.name in OLD_MODULES for a in n.names) or isinstance(n, ast.ImportFrom) and not n.level and n.module in OLD_MODULES:
            old = True
    return 3 if new else 2 if old else 0


def read_text(path):
    with io.open(path, 'rb') as f:
        b = f.read()
    try:
        return b.decode('utf-8-sig')
    except UnicodeDecodeError:
        return b.decode('latin-1')


def family(path):
    """The folder that answers for a file: the one of the game, or its framework."""
    for d in sorted(Finder.folders, key=len, reverse=True):
        if path.startswith(d.rstrip('/\\') + os.sep):
            own = os.path.join(d, 'procgame')
            return own if path.startswith(own + os.sep) else d
    return os.path.dirname(path)


def files_of(folder):
    for d, dirs, files in os.walk(folder):
        dirs[:] = sorted(n for n in dirs if not n.startswith('.') and n not in ('procgame', '__pycache__'))
        for f in sorted(files):
            if f.endswith('.py'):
                yield os.path.join(d, f)


def answer(folder):
    """A game whose files are all possible in both is an old one, unless one of them is clearly new."""
    if folder not in answers:
        found = {dialect(read_text(f)) for f in files_of(folder)}
        answers[folder] = 3 if 3 in found and 2 not in found else 2
    return answers[folder]


def open3(name, *a, **k):
    return io.open(resolve(name), *a, **k)


# What a Python 3 module gets another version of: it must see the folder and the clock of the game too
PYTHON3_MODULES = {'os', 'glob', 'shutil', 'logging', 'sqlite3', 'zipfile', 'time', 'PIL', 'serial', 'OSC', 'cv2'}


def import3(name, globals=None, locals=None, fromlist=(), level=0):
    if level == 0 and name.partition('.')[0] in PYTHON3_MODULES:
        return import_(name, None, None, fromlist, 0)
    return builtins.__import__(name, globals, locals, fromlist or (), level)


def export(folder, to):
    """Writes the Python 3 version of a game, for who wants to read it or to change it."""
    n = 0
    for f in files_of(folder):
        text = read_text(f)
        if (dialect(text) or answer(folder)) == 2:
            with io.open(f, 'rb') as h:
                text = syntax(h.read())
            first = text.split('\n', 1)[0]
            head = [MARK, '# (remove the line above once the file no longer needs the behaviour of Python 2: 7 / 2 = 3, range() is a list...)']
            text = '\n'.join([first, *head, text.partition('\n')[2]] if first.startswith('#!') else [*head, text])
            text = re.sub(r'^#.*coding[:=].*\n', '', text, count=1, flags=re.M) if re.search(r'^#.*coding[:=]', '\n'.join(text.split('\n')[:5]), re.M) else text
        out = os.path.join(to, os.path.relpath(f, folder))
        data = text.encode('utf-8')
        try:
            with io.open(out, 'rb') as h:
                if h.read() == data:
                    continue
        except OSError:
            pass
        if not os.path.isdir(os.path.dirname(out)):
            os.makedirs(os.path.dirname(out))
        with io.open(out, 'wb') as h:
            h.write(data)
        n += 1
    return n


# ---- Loading ----------------------------------------------------------------------------------------------

BUILTINS = {
    **vars(builtins), 'range': range_, 'xrange': xrange_, 'map': map_, 'filter': filter_, 'zip': zip_, 'reduce': reduce_, 'sorted': sorted_, 'cmp': cmp, 'round': round_, 'ord': ord_, 'unichr': chr, 'raw_input': input_,
    'min': _best(min, py2lt_), 'max': _best(max, py2gt_), 'open': File, 'file': File, 'long': int_like(int), 'unicode': Unicode('unicode', (), {}), 'basestring': Unicode('basestring', (), {}), 'buffer': lambda o, *a: o,
    'apply': lambda f, a=(), k={}: f(*a, **k), 'execfile': execfile, 'exec': exec_, 'repr': ascii, 'getattr': getattr_, 'hasattr': hasattr_, 'eval': eval_, 'reload': reload_, 'intern': sys.intern, 'coerce': lambda a, b: (a + 0 * b, b + 0 * a), 'print': print_, 'StandardError': Exception,
    '__import__': import_, '__build_class__': build_class, 'py2div_': py2div_, 'py2raise_': py2raise_, 'py2lt_': py2lt_, 'py2gt_': py2gt_, 'py2le_': py2le_, 'py2ge_': py2ge_, 'py2list_': py2list_, 'py2iter_': py2iter_,
    'py2view_': py2view_, 'py2next_': py2next_, 'py2has_key_': py2has_key_, 'py2sort_': py2sort_, 'py2encode_': py2encode_, 'py2decode_': py2decode_, 'py2translate_': py2translate_,
}

syntax = None  # bytes -> str: the converter, given by the host
cache = None  # A folder for the converted modules


PYTHON3_BUILTINS = {**vars(builtins), 'open': open3, '__import__': import3}


def prepare(g):
    g.setdefault('__builtins__', BUILTINS)
    return g


def compile_source(source, path, kind=2):
    """The code of a source (bytes): 2 for Python 2, 1 for Python 3 that behaves like Python 2, 3 for Python 3."""
    if kind == 3:
        return compile(source, path, 'exec', dont_inherit=True)
    f = None
    if cache:
        key = hashlib.sha256(b'%d %d %s %s\0' % (VERSION, kind, importlib.util.MAGIC_NUMBER, path.encode('utf-8', 'surrogateescape')) + source).hexdigest()[:32]
        f = os.path.join(cache, key)
        try:
            with io.open(f, 'rb') as h:
                return marshal.loads(h.read())
        except (OSError, ValueError, EOFError, TypeError):
            pass
    with warnings.catch_warnings():
        warnings.simplefilter('ignore')
        tree = ast.parse(syntax(source) if kind == 2 else source, path)
        future = {a.name for n in tree.body if isinstance(n, ast.ImportFrom) and n.module == '__future__' for a in n.names}
        tree = ast.fix_missing_locations(Python2('division' in future).visit(tree))
        code = compile(tree, path, 'exec', dont_inherit=True)
    if f:
        try:
            if not os.path.isdir(cache):  # From the box of Windows the folders above are not there: makedirs would make them
                os.makedirs(cache)
            part = '%s.%d' % (f, os.getpid())
            with io.open(part, 'wb') as h:
                h.write(marshal.dumps(code))
            os.replace(part, f)
        except OSError:
            pass
    return code


def execute(path, g):
    """Runs a file as the Python it is written for."""
    text = read_text(path)
    kind = dialect(text) or answer(family(path))
    with io.open(path, 'rb') as f:
        code = compile_source(f.read(), path, kind)
    g['__builtins__'] = PYTHON3_BUILTINS if kind == 3 else BUILTINS
    exec(code, g)


class Loader(importlib.abc.Loader):
    def __init__(self, path): self.path = path
    def create_module(self, spec): return None

    def exec_module(self, module):
        g = module.__dict__
        g['__file__'] = self.path
        execute(self.path, g)
        for hook in Finder.after.get(module.__name__, ()):
            hook(module)


class Finder(importlib.abc.MetaPathFinder):
    """The modules of the Python 2 folders."""
    folders = []
    known = frozenset()  # sys.path before the game: what it adds holds Python 2 modules
    pattern = None  # (regular expression, function): the same for all the names that match
    replaced = {}  # name -> function that returns the content of the module
    after = {}  # name -> functions called with the module once it is loaded

    @classmethod
    def own(cls, name):
        return any(os.path.isfile(os.path.join(d, name + '.py')) or os.path.isfile(os.path.join(d, name, '__init__.py')) for d in cls.homes())

    @classmethod
    def homes(cls):
        # What the game adds may be another way to write a folder of Python 3
        more = [d for d in dict.fromkeys(sys.path) if d not in cls.known and d not in cls.folders]
        return cls.folders + [d for d in more if os.path.realpath(d) not in cls.known]

    def find_spec(self, name, path=None, target=None):
        if name in self.replaced or (self.pattern and self.pattern[0].search(name) and any(os.path.isfile(os.path.join(d, name.replace('.', os.sep) + e)) for d in self.homes() for e in ('.py', os.sep + '__init__.py'))):
            return importlib.util.spec_from_loader(name, Replaced())
        parent, _, last = name.rpartition('.')
        if parent and not isinstance(getattr(getattr(sys.modules.get(parent), '__spec__', None), 'loader', None), Loader):
            return None  # Inside a package of Python 3
        for d in path if path is not None else self.homes():
            p = os.path.join(d, last)
            for f, package in ((os.path.join(p, '__init__.py'), True), (p + '.py', False)):
                if os.path.isfile(f):
                    return importlib.util.spec_from_file_location(name, f, loader=Loader(f), submodule_search_locations=[p] if package else None)
        return None


class Replaced(importlib.abc.Loader):
    def create_module(self, spec): return None
    def exec_module(self, module): module.__dict__.update((Finder.replaced.get(module.__name__) or Finder.pattern[1])())


def install(folders, converter, cache_folder=None, home=None):
    global syntax, cache, cwd
    syntax, cache, cwd = converter, cache_folder, home
    aliases[:] = folders
    answers.clear()
    Finder.folders[:] = folders
    Finder.known = frozenset(sys.path) | frozenset(os.path.realpath(d) for d in sys.path)
    if not any(isinstance(f, Finder) for f in sys.meta_path):
        sys.meta_path.insert(0, Finder())


def forget():
    """Drops the Python 2 modules, before another game."""
    for n, m in list(sys.modules.items()):
        if isinstance(getattr(getattr(m, '__spec__', None), 'loader', None), (Loader, Replaced)):
            del sys.modules[n]


def run_file(path, name='__main__'):
    g = {'__name__': name, '__file__': path}
    execute(path, g)
    return g
