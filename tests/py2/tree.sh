#!/bin/bash
# tree.sh CORPUS CONVERTED OUT [FILE] : compares the trees of the original (Python 2.7) and of the converted files (3.15)
T=$(cd "$(dirname "$0")" && pwd); R="docker run --rm --network none --user $(id -u):$(id -g) -v $T:/t:ro -v $1:/a:ro -v $2:/b:ro -v $3:/o"
$R python:2.7-slim python /t/tree.py /a /o/t2.tsv $4 2>/dev/null & $R python:3.15 python -I /t/tree.py /b /o/t3.tsv $4; wait
python3 - "$3" "$4" <<'P'
import sys, collections
def load(f):
    d = collections.OrderedDict()
    for l in open(f, encoding='latin-1'):
        p, i, h, r = l.rstrip('\n').split('\t', 3); d[p, int(i)] = (h, r)
    return d
a, b = load(sys.argv[1] + '/t2.tsv'), load(sys.argv[1] + '/t3.tsv')
files = {k[0] for k in a}
diff = [k for k in a if a[k][0] != b.get(k, ('',))[0]]
more = [k for k in b if k not in a and k[0] in files]
print('files', len(files), 'statements', len(a), 'different', len(diff), 'in', len({k[0] for k in diff}), 'files; added', len(more))
for k in diff[:12]:
    print(k)
    if sys.argv[2]:
        x, y = a[k][1], b[k][1]; i = next((i for i in range(min(len(x), len(y))) if x[i] != y[i]), 0)
        print('   2:', x[max(0, i - 80):i + 120]); print('   3:', y[max(0, i - 80):i + 120])
P
