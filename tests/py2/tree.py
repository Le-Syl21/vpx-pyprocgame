# Writes a fingerprint of the syntax tree of every file, the same in Python 2.7 (original) and Python 3 (converted).
# tree.py DIR OUT
import ast, hashlib, os, re, sys, warnings
warnings.simplefilter('ignore')
PY2 = sys.version_info[0] == 2
if PY2: text_types = (str, unicode); numbers = (int, long, float, complex)
else: text_types = (str, bytes); numbers = (int, float, complex)

def text(s):
    if not isinstance(s, str): s = s.encode('unicode_escape') if PY2 else s.decode('latin-1')
    return re.sub(r'(\\x[89a-f][0-9a-f]|\\u[0-9a-f]{4}|[^\x00-\x7f])+', '?', s)
def many(l): return '[' + ','.join(dump(x) for x in l) + ']'
def call(name, *a): return name + '(' + ';'.join(a) + ')'
def name(n): return n[:-1] if n in ('async_', 'await_', 'nonlocal_') else n
def const(v):
    if isinstance(v, bool) or v is None: return 'N:' + str(v)
    if isinstance(v, numbers): return '#' + repr(v).rstrip('L')
    return 'S:' + text(v)

lambdas = [0]
def args2(a):
    """Parameters; a tuple becomes P, and its unpacking is listed apart."""
    def one(p): return 'P' if isinstance(p, (ast.Tuple, ast.List)) else (p.id if PY2 else p.arg)
    l = [name(one(p)) for p in a.args]
    l = ['P' if p.startswith('py2p') else p for p in l]
    var = [a.vararg, a.kwarg] if PY2 else [a.vararg and a.vararg.arg, a.kwarg and a.kwarg.arg]
    return ','.join(l) + '|' + str(var) + '|' + many(a.defaults)

def body(l):
    out, i = [], 0
    for s in l:
        # The unpacking added for the tuple parameters and the exceptions
        if not PY2 and isinstance(s, ast.Assign):
            v = s.value.value if isinstance(s.value, ast.Attribute) else s.value
            if isinstance(v, ast.Name) and v.id.startswith('py2p'): continue
        out.append(dump(s))
    return '{' + '\n'.join(out) + '}'

def dump(n):
    if n is None: return '-'
    if isinstance(n, list): return many(n)
    if isinstance(n, text_types): return name(text(n))
    if not isinstance(n, ast.AST): return const(n)
    k = type(n).__name__
    if k == 'Str' or k == 'Bytes': return const(n.s)
    if k == 'Num': return const(n.n)
    if k == 'Constant': return const(n.value) if n.value is not Ellipsis else 'Ellipsis'
    if k == 'Name': return 'N:' + name(n.id)
    if k == 'Index' : return dump(n.value)
    if k == 'Expr' and not PY2 and isinstance(n.value, ast.Call) and isinstance(n.value.func, ast.Name):
        f, c = n.value.func.id, n.value
        if f == 'print' and not FUNCTION[0]:
            kw = dict((x.arg, x.value) for x in c.keywords)
            a = c.args[0].value.elts if c.args and isinstance(c.args[0], ast.Starred) else c.args
            return call('Print', dump(kw.get('file')), many(a), str('end' not in kw))
        if f == 'exec':
            a = list(c.args) + [None, None]
            return call('Exec', dump(a[0]), dump(a[1]), dump(a[2]))
    if k == 'Print': return call('Print', dump(n.dest), many(n.values), str(n.nl))
    if k == 'Exec':
        a = [n.body, n.globals, n.locals]
        if isinstance(n.body, ast.Tuple) and n.globals is None: a = (list(n.body.elts) + [None, None])[:3]
        return call('Exec', *[dump(x) for x in a])
    if k == 'Raise':
        if PY2:
            a = [n.type, n.inst, n.tback]
            v = n.inst.left if isinstance(n.inst, ast.BinOp) and isinstance(n.inst.op, ast.Mod) else n.inst
            if isinstance(v, ast.Str) and n.tback is None:  # raise E, "x" is raise E("x")
                return call('Raise', call('Call', dump(n.type), many([n.inst]), '', '-', '-'), '-', '-')
        else:
            e = n.exc
            a = list(e.args) if isinstance(e, ast.Call) and isinstance(e.func, ast.Name) and e.func.id == 'py2raise_' else [e]
            a = (a + [None, None])[:3]
        return call('Raise', *[dump(x) for x in a])
    if k == 'Repr': return call('Repr', dump(n.value))
    if k == 'Call':
        if PY2:
            kw = [str(x.arg) + '=' + dump(x.value) for x in n.keywords]
            star, star2 = dump(n.starargs), dump(n.kwargs)
            a = n.args
        else:
            if isinstance(n.func, ast.Name) and n.func.id == 'repr' and SOURCE[0][n.lineno - 1].encode()[n.col_offset:n.col_offset + 6] == b'repr((': return call('Repr', dump(n.args[0]))
            if isinstance(n.func, ast.Lambda) and n.args and isinstance(n.args[-1], ast.Starred) and isinstance(n.args[-1].value, ast.Name) and n.args[-1].value.id.startswith('py2p'): return dump(n.func.body)
            kw = [name(x.arg) + '=' + dump(x.value) for x in n.keywords if x.arg]
            star = ([dump(x.value) for x in n.args if isinstance(x, ast.Starred)] + ['-'])[0]
            star2 = ([dump(x.value) for x in n.keywords if not x.arg] + ['-'])[0]
            a = [x for x in n.args if not isinstance(x, ast.Starred)]
        return call('Call', dump(n.func), many(a), ','.join(kw), star, star2)
    if k in ('TryExcept', 'TryFinally', 'Try'):
        final, handlers, orelse, b = getattr(n, 'finalbody', []), getattr(n, 'handlers', []), getattr(n, 'orelse', []), n.body
        if k == 'TryFinally' and len(b) == 1 and type(b[0]).__name__ == 'TryExcept': handlers, orelse, b = b[0].handlers, b[0].orelse, b[0].body
        elif k == 'Try' and not handlers and len(b) == 1 and isinstance(b[0], ast.Try) and not b[0].finalbody: handlers, orelse, b = b[0].handlers, b[0].orelse, b[0].body
        return call('Try', body(b), many(handlers), body(orelse), body(final))
    if k == 'ExceptHandler':
        t = n.name.id if PY2 and isinstance(n.name, ast.Name) else ('P' if PY2 and n.name is not None else n.name)
        if t and t.startswith('py2p'): t = 'P'
        return call('Handler', dump(n.type), str(t), body(n.body))
    if k == 'With':
        items = [(n.context_expr, n.optional_vars)] if PY2 else [(i.context_expr, i.optional_vars) for i in n.items]
        r = body(n.body)
        if PY2 and len(n.body) == 1 and isinstance(n.body[0], ast.With): pass
        for c, v in reversed(items): r = call('With', dump(c), dump(v), r if r.startswith('{') else '{' + r + '}')
        return r
    if k == 'arguments': return args2(n)
    if k == 'FunctionDef': return call('Def', name(n.name), args2(n.args), body(n.body), many(n.decorator_list))
    if k == 'ClassDef': return call('Class', n.name, many(n.bases), body(n.body), many(n.decorator_list))
    if k == 'UnaryOp' and isinstance(n.op, ast.USub):
        v = getattr(n.operand, 'n', getattr(n.operand, 'value', None)) if type(n.operand).__name__ in ('Num', 'Constant') else None
        if isinstance(v, numbers): return const(-v)
    if k in ('Load', 'Store', 'Del', 'Param', 'AugLoad', 'AugStore'): return ''
    if k == 'Attribute': return dump(n.value) + '.' + name(n.attr)
    if k == 'ImportFrom': return call(k, str(n.module), many(n.names), str(n.level or 0))
    if k == 'ExtSlice': return call('Tuple', many(n.dims))
    out = []
    for f in n._fields:
        if f in ('ctx', 'kind', 'type_comment', 'type_ignores', 'is_async', 'type_params', 'returns', 'is_lazy'): continue
        v = getattr(n, f, None)
        out.append(body(v) if f in ('body', 'orelse') and isinstance(v, list) else dump(v))
    return call(k, *out)

FUNCTION, SOURCE = [False], [[]]
root, out = sys.argv[1], open(sys.argv[2], 'w')
sys.setrecursionlimit(20000)
for d, _, fs in os.walk(root):
    for f in sorted(fs):
        if not f.endswith('.py'): continue
        p = os.path.join(d, f)
        try:
            if PY2: s = open(p, 'rU').read() + '\n'
            else: s = open(p, encoding='utf-8').read()
            SOURCE[0] = s.split('\n'); FUNCTION[0] = 'print_function' in s
            t = ast.parse(s, p)
            for i, x in enumerate(t.body):
                r = dump(x)
                out.write('%s\t%d\t%s\t%s\n' % (os.path.relpath(p, root), i, hashlib.md5(r if PY2 else r.encode('utf-8', 'replace')).hexdigest(), r[:20000].replace('\n', '\\n') if len(sys.argv) > 3 and sys.argv[3] in p else ''))
        except (SyntaxError, IndentationError): pass
        except Exception as e: sys.stderr.write("%s: %r\n" % (p, e))
