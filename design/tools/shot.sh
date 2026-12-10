# usage: bash shot.sh out.png [height]  -- full-page screenshot of mockup.html in headless Edge
E="/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
D="$(cd "$(dirname "$0")/.." && pwd)"
"$E" --headless --disable-gpu --allow-file-access-from-files --window-size=1400,${2:-8600} --screenshot="$(cygpath -w "$1")" "file:///$(cygpath -m "$D")/mockup.html"
