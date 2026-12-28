# -*- coding: utf-8 -*-
# Run by Python 2.7 and by the plugin: both must print the same thing.
import sys, os, struct, string, types, itertools, random, time, copy, re, math
from StringIO import StringIO
import cStringIO, Queue, thread, threading, ConfigParser, cPickle, pickle, hashlib, binascii, base64, zlib, json, collections, operator, tempfile, urllib, locale, array, inspect
from string import maketrans, letters

def show(*a): print ' | '.join(repr(v) for v in a)

print "numbers"
show(7 / 2, -7 / 2, 7.0 / 2, 7 // 2, 0777, 1 / 3 * 3, 10L == 10, 7 % -3)
x = 7; x /= 2; show(x)
d = {'a': 9}; d['a'] /= 2; show(d)
class O: pass
o = O(); o.v = [9]; o.v[0] /= 4; show(o.v)
def once(l=[]): l.append(1); return len(l) - 1
l = [10, 20, 30]; l[once()] /= 3; show(l)
show(round(2.5), round(-2.5), round(2.675, 2), round(3.14159, 2), round(12345, -2), round(0.5), round(1.5))
show(int(3.9), long(4) == 4, int('12'), isinstance(3, (int, long)), type(3) == types.IntType, float('1.5'))
show(divmod(7, 2), abs(-3), pow(2, 10), sum([1, 2.5]), min(3, 1), max([1, 5, 2]), hex(255), oct(8) in ('010', '0o10'))
show(cmp(1, 2), cmp('b', 'a'), cmp([1], [1]), cmp(None, 1), cmp((1, 2), (1, 3)))

print "order of anything"
show(None < 0, None > -5, 5 < 'a', None < 'a', max(None, 3), min(None, 3), sorted([3, None, 'b', 1, 'a']), 1 < 2 < 3, 3 > None > -1, (None, 1) < (0, 1))
l = [3, None, 1]; l.sort(); show(l)
l = ['bb', 'a', 'ccc']; l.sort(lambda a, b: cmp(len(a), len(b))); show(l); l.sort(key=len, reverse=True); show(l)
show(sorted([3, 1, 2], lambda a, b: b - a), sorted([1, 2, 3], cmp=lambda a, b: cmp(b, a)), sorted({'b': 1, 'a': 2}.items(), key=lambda (k, v): v))

print "lists"
d = {'one': 1}
k = d.keys(); k.sort(); show(k, d.values(), d.items(), d.has_key('one'), d.has_key(2), [i for i in d.iteritems()], list(d.iterkeys()), list(d.itervalues()))
for key in d.keys(): del d[key]
show(d, range(3), range(5, 0, -2), range(0), map(str, [1, 2]), map(None, [1, 2], 'a'), map(lambda a, b: (a, b), [1, 2], [3]), filter(None, [0, 1, 2]), filter(lambda c: c > 'a', 'abc'), filter(None, (0, 1)), zip('ab', [1, 2, 3]), zip())
show(reduce(lambda a, b: a * b, [1, 2, 3, 4]), list(xrange(2)), len(xrange(5)), xrange(5)[2], range(3) + [9], [1, 2] + map(int, '34'))
show([c for c in 'xyz'], c)
def leak():
    r = [i * 2 for i in range(4) if i]
    return r, i
show(leak())
def leak2():
    r = [(a, b) for a, b in [(1, 2), (3, 4)]]
    return r, a, b
show(leak2())
i = 'before'; g = list(i for i in range(3)); show(i)

print "exceptions"
class E(Exception): pass
try: raise E, 'message'
except E, e: show(str(e), e.args)
show(str(e))
try: raise E, ('a', 2)
except (E, ValueError), e: show(e.args)
try: raise ValueError
except ValueError, e: show(e.args)
try: {}['x']
except KeyError, (k,): show(k)
try:
    try: 1 / 0
    except ZeroDivisionError, z: raise E('second')
except E, e: show(e.args, z.__class__.__name__, sys.exc_info()[0].__name__)
def f():
    try: return int('x')
    except ValueError, err: pass
    return str(err)
show(f())
try: assert False, 'said'
except AssertionError, e: show(str(e))
try: raise IOError, (2, 'none')
except IOError, (n, s): show(n, s)

print "text and bytes"
s = struct.pack('<HBB', 0x1234, 1, 255); show(len(s), ord(s[0]), s[1] == '\x12', [ord(c) for c in s], struct.unpack('<HBB', s), struct.unpack('<4s', s)[0] == s, type(s) == str)
name = os.path.join(tempfile.mkdtemp(), 'f.bin')
f = open(name, 'wb'); f.write(s); f.write('\r\nabc\xe9'); f.close()
f = open(name, 'rb'); data = f.read(2); show(data == '4\x12', f.tell()); f.seek(-4, 2); show(f.read()); f.seek(1, 0); f.seek(1, 1); show(ord(f.read(1))); f.close(); show(f.closed)
f = file(name, 'w'); print >>f, 'one', 2; print >>f, 'three',; f.write('\nlast'); f.close()
show(open(name).read(), open(name).readlines(), [l for l in open(name)], open(name, 'rU').readline(), os.path.getsize(name))
with open(name) as f: show(f.next(), f.next())
show('\xff\x00'.encode('hex'), 'ff00'.decode('hex') == '\xff\x00', binascii.hexlify('\x01\xab'), base64.b64encode('\xff\xfe'), base64.b64decode('//4=') == '\xff\xfe', zlib.decompress(zlib.compress('abc\xff')) == 'abc\xff')
show(hashlib.md5('abc\xff').hexdigest(), hashlib.sha1('x').hexdigest(), binascii.crc32('abc') & 0xffffffff, u'\xe9'.encode('utf-8') == '\xc3\xa9', len(u'\xe9'.encode('utf-8')), '\xc3\xa9'.decode('utf-8') == u'\xe9')
show(isinstance('a', basestring), isinstance('a', str), isinstance(u'a', unicode), isinstance(1, basestring), type('') in (types.StringType, types.UnicodeType), str(u'a') == 'a', unicode('a') == 'a', unicode('\xc3\xa9', 'utf-8') == u'\xe9')
show(ord('a'), chr(200) == '\xc8', len(chr(200)), unichr(8364) == u'€', 'aé', len('€'), len(u'€'), str(ur'\d'), len(r'\u12'))
show('abc'.translate(maketrans('ab', 'xy')), 'abc'.translate(maketrans('', ''), 'b'), 'abc'.translate(None, 'ac'), string.join(['a', 'b'], '-'), string.upper('a'), string.replace('aba', 'a', 'c'), string.zfill(5, 3), string.atoi('7'), string.split('a b'), letters[:3] in ('abc', 'ABC'), string.lowercase[:2])
show('%d %s %5.2f %r %x' % (3.7, None, 2, 'q', 255), '%(a)s' % {'a': 1}, `1 + 2`, `'x'`, 'abc'[::-1], 'a,b'.split(','), 'x' * 3)
b = StringIO(); b.write('ab'); b.write('\xff'); print >>b, 'end'; show(b.getvalue(), StringIO('l1\nl2').readlines(), cStringIO.StringIO('xyz').read(2)); b.seek(0); show(b.read(1), b.tell())
show(pickle.loads(pickle.dumps({'a': [1, 'b\xff']})), cPickle.loads(cPickle.dumps((1, 2), 2)), pickle.loads("(dp0\nS'k'\np1\nI5\ns."))
f = open(name, 'wb'); cPickle.dump([1, 'z'], f, 2); f.close(); show(cPickle.load(open(name, 'rb')))
a = array.array('B', [1, 2, 255]); show(a.tostring(), a[2]); a = array.array('H'); a.fromstring('\x01\x00\x02\x00'); show(a.tolist())
show(json.loads('{"a": [1, 2.5, null]}')['a'], json.dumps([1, 'x']), urllib.quote('a b'), urllib.urlencode({'a': 1}))

print "classes"
class Old:
    kind = 'old'
    def __init__(self, v): self.v = v
    def __cmp__(self, other): return cmp(self.v, other.v)
    def __nonzero__(self): return self.v != 0
    def __div__(self, n): return Old(self.v / n)
    def __getslice__(self, a, b): return (a, b if b < 1000 else 'end')
    def __getitem__(self, i): return i
    def __str__(self): return 'Old(%s)' % self.v
show(Old(1) < Old(2), Old(2) == Old(2), Old(2) != Old(2), bool(Old(0)), str(Old(9) / 2), Old(1)[1:3], Old(1)[2:], Old(1)[5], sorted([Old(3), Old(1)])[0].v, max(Old(3), Old(7)).v)
class It:
    def __init__(self): self.n = 0
    def __iter__(self): return self
    def next(self):
        self.n += 1
        if self.n > 3: raise StopIteration
        return self.n
show(list(It()), It().next(), [v for v in It()])
class Meta(type):
    def __new__(m, name, bases, d): d['made'] = name; return type.__new__(m, name, bases, d)
class Made(object):
    __metaclass__ = Meta
class Child(Made): pass
show(Made.made, Child.made)
class Eq(object):
    def __eq__(self, o): return True
show(len({Eq(): 1}), Eq() == 3)
class A: 
    def who(self): return 'A'
class B(A):
    def who(self): return 'B' + A.who(self)
class C(A, B): pass
show(B().who(), isinstance(B(), A), B.__name__, B().who.im_self.__class__.__name__, B().who.im_func.func_name, f.__class__ != None)
def g(a, (b, c), d=3): return a, b, c, d
show(g(1, (2, 4)), (lambda (x, y), z: x + y + z)((1, 2), 3), inspect.getargspec(leak).args, (lambda (a, (b, c)): a + b + c)((1, (2, 3))))
def g2((a, b)):
    'documentation'
    if a: return b
show(g2((1, 'q')))

print "code in text"
exec 'y = 5 / 2'
show(y, eval('7 / 2'), eval(' 1 <> 2 '), eval('[x for x in (1, 2)]'))
ns = {}; exec "def h(a): return a / 2\nprint 'inside', h(5)" in ns; show(ns['h'](9))
execfile_name = os.path.join(os.path.dirname(name), 'x.py'); open(execfile_name, 'w').write('z = 9 / 2\nprint "x", z\n'); execfile(execfile_name); show(z)

print "modules"
q = Queue.Queue(); q.put(1); show(q.get(), q.empty())
try: q.get_nowait()
except Queue.Empty: print 'empty'
c = ConfigParser.ConfigParser(); c.readfp(StringIO('[s]\na = 1\nb = %(a)s2\n')); show(c.get('s', 'a'), c.getint('s', 'b'), c.sections()); c.set('s', 'n', '4'); show(c.get('s', 'n'))
show([v for v in itertools.izip([1, 2], 'ab')], list(itertools.imap(abs, [-1])), list(itertools.ifilter(None, [0, 3])), collections.OrderedDict([(1, 2)]).keys(), issubclass(dict, collections.Mapping))
done = []; thread.start_new_thread(lambda: done.append(1), ()); time.sleep(0.2); t = threading.Thread(target=lambda: done.append(2)); t.start(); t.join(); show(done, t.isAlive())
random.seed(1); show(random.randint(1, 1), random.choice([5]), random.randrange(3, 4), len(random.sample(set([1, 2, 3]), 2)))
show(sys.maxint > 2 ** 30, time.clock() >= 0, os.getcwdu() == os.getcwd(), copy.deepcopy([1, [2]]), operator.itemgetter(1)([4, 5]), locale.format('%d', 1234, True) in ('1234', '1,234'), math.floor(2.5), re.sub('a(.)', r'\1', 'abac'))
from types import *
show(type([]) is ListType, type(None) is NoneType, type(3) is IntType, isinstance('x', StringTypes), type(show) is FunctionType)
show(math.floor(7) / 2, math.ceil(2.1), operator.div(7, 2), (1, 'a') > (1, None), [2, None] < [2, 0], repr('\xe9'), `u'a'`[-3:])
show(hasattr({}, 'has_key'), hasattr({}, 'nothing'), getattr({1: 2}, 'iteritems')().next(), hasattr('', 'decode'), hasattr(iter([]), 'next'), getattr(3, 'x', 4), hasattr(leak, 'func_name'))
print 'end',
print 'of', 'test'
print 'tab\n',
print 'x',
print
print ('%s!') % 'done'
print ('a', 1)
