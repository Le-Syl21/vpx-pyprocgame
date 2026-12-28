#!/bin/bash
# Same program in Python 2.7 and in the plugin: the outputs must be the same
cd "$(dirname "$0")/../.." && mkdir -p target-py out
U="--user $(id -u):$(id -g) -e HOME=/tmp"; TC=$(ls -d $HOME/.rustup/toolchains/1.101*)
docker run --rm $U -e CARGO_HOME=/w/target-py/cargo -e CARGO_TARGET_DIR=/w/target-py -e PYO3_PYTHON=/usr/local/bin/python3.15 -v $TC:/tc:ro -v $PWD:/w -w /w python:3.15 bash -c 'PATH=/tc/bin:$PATH cargo build -q --bin pyrun' || exit 1
docker run --rm --network none $U -v $PWD/tests/py2:/t:ro python:2.7-slim python /t/semantics.py > out/two.txt 2>&1
docker run --rm --network none $U -e LD_LIBRARY_PATH=/usr/local/lib -v $PWD:/w:ro python:3.15 /w/target-py/debug/pyrun /w/tests/py2/semantics.py > out/three.txt 2>&1
wc -l out/two.txt out/three.txt | head -2; diff out/two.txt out/three.txt && echo SAME
