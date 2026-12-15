#!/bin/bash
set -euo pipefail
R=/private/tmp/xread-s1a/fold4e
D=${1:?expected run directory}
cd "$R"
echo 'af12edc7bd43f537c250f123ccfe24b32cfe83c30906bc11cc37f01c1c49389a  pre4e-python.tgz' | shasum -a 256 -c - >&2
echo '3c2ce8f525f061874473667b2e7982bf78cfc9a401c726254c7061f92eff5e81  pre4e-truth_java.rs' | shasum -a 256 -c - >&2
mkdir "$D/base"
tar -xzf "$R/pre4e-python.tgz" -C "$D/base"
cp "$R/pre4e-truth_java.rs" "$D/base/tests/xread_tools/truth_java.rs"
