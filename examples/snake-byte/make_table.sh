#!/bin/bash
# make_table.sh : builds "Snake Byte.vpx" from make_table.py and table.vbs. Needs vpxtool, and Python 3 with Pillow (PYTHON=...)
set -e
cd "$(dirname "$0")"; T=$(mktemp -d)
vpxtool new "$T/t.vpx" > /dev/null; vpxtool extract "$T/t.vpx" > /dev/null
rm "$T/t.vpx" "$T/t/materials-old.json"
${PYTHON:-python3} make_table.py "$T/t"
vpxtool assemble "$T/t" "$T/t.vpx" > /dev/null
mv "$T/t.vpx" "Snake Byte.vpx"; rm -r "$T"
ls -l "Snake Byte.vpx"
