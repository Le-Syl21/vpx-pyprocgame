# Python 2.7: which files of the corpus are valid Python 2?
import os, sys
for d, _, fs in os.walk(sys.argv[1]):
    for f in sorted(fs):
        if not f.endswith('.py'): continue
        p = os.path.join(d, f)
        try:
            compile(open(p, 'rU').read() + '\n', p, 'exec', 0, 1); r = 'ok'
        except Exception as e: r = 'BAD ' + repr(e).replace('\n', ' ')[:120]
        print os.path.relpath(p, sys.argv[1]) + '\t' + r
