set -euo pipefail
s=scripts/explorer
dest=target/window16/guest
python3 -B "$s"/frame-delivery/stage.py "$dest"
cp -R target/memory16/toolbox "$dest"
cp "$s"/{input-route/Match.m,input-pacing/pacing.py,frame-submit/Submit.m,frame-submit/submit.py,input-restart/restart.py,drain-window/probe.py,drain-window/guest.sh} "$dest"
cd "$dest"
for tool in frames submit pacing restart probe; do python3 -B "$tool.py" stage; done

