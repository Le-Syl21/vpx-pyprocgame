# Python 3: every file valid in Python 2 must be valid once converted. check315.py CONV LIST
import ast, collections, os, sys, warnings
warnings.simplefilter('ignore')
ok = bad = both = 0; errors = collections.defaultdict(list)
for l in open(sys.argv[2], encoding='latin-1'):
    p, r = l.rstrip('\n').split('\t')
    f = os.path.join(sys.argv[1], p)
    if not os.path.exists(f): continue
    try: ast.parse(open(f, encoding='utf-8').read()); good = True
    except Exception as e: good, err = False, e
    if r == 'ok':
        if good: ok += 1
        else: bad += 1; errors[str(getattr(err, 'msg', err))[:60]].append('%s:%s: %s' % (p, getattr(err, 'lineno', '?'), (getattr(err, 'text', '') or '').strip()[:110]))
    elif good: both += 1
    else: errors['(not Python 2 either) ' + r[:50]].append(p)
print('valid Python 2: %d, converted %d, failed %d; not valid Python 2 but converted: %d' % (ok + bad, ok, bad, both))
for k, v in sorted(errors.items(), key=lambda kv: -len(kv[1])): print(len(v), k, *v[:3], sep='\n    ')
