#!/bin/sh
# Assembles the public demo: the portal's own pages plus a simulated back end (demo.js).
#
#   portal/demo/build.sh OUT_DIR
#
# The result is a static site: open it with any web server, e.g.
#   python3 -m http.server --directory OUT_DIR 8094
set -eu
out=${1:?usage: build.sh OUT_DIR}
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$out"
cp "$here"/../static/* "$out"/
cp "$here"/../seed/plan.json "$here"/demo.js "$here"/demo.css "$out"/
# The simulator goes before app.js, its style after the page's own.
sed -i \
    -e 's|<script src="app.js"></script>|<script src="demo.js"></script>\n<script src="app.js"></script>|' \
    -e 's|<link rel="stylesheet" href="style.css">|<link rel="stylesheet" href="style.css">\n<link rel="stylesheet" href="demo.css">|' \
    "$out/index.html"
if ! grep -q 'src="demo.js"' "$out/index.html" || ! grep -q 'href="demo.css"' "$out/index.html"; then
    echo "index.html has changed: the demo could not be added to it" >&2
    exit 1
fi
echo "demo site in $out"
