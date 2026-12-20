"""Transfer the private fixture only to the reserved guest bridge peer."""
from pathlib import Path
import os
import re
import secrets
import shlex
import socket
import subprocess
import sys

src, folder, bridge, guest = sys.argv[1:]
assert re.fullmatch(r"/tmp/voice\.[a-zA-Z0-9]+", folder)
secret = secrets.token_hex(24)
with socket.socket() as server:
    server.bind((bridge,0))
    server.settimeout(25)
    server.listen()
    code = f"""import socket,sys
s=socket.create_connection({server.getsockname()},20)
s.sendall(b'{secret}')
while chunk:=s.recv(262144):
    sys.stdout.buffer.write(chunk)
"""
    command = "set -o pipefail; cd "+folder+" && python3 -c "+shlex.quote(code)+" | tar xf -"
    with subprocess.Popen(["/Applications/Sheprd.app/Contents/MacOS/sheprd","machine","exec","moonframe-cast","--timeout","70","--","/bin/bash","-ec",command]) as proc:
        conn, addr = server.accept()
        with conn:
            conn.settimeout(30)
            assert addr[0]==guest and conn.recv(48,socket.MSG_WAITALL)==secret.encode()
            conn.setblocking(True)
            subprocess.run(["tar","cf","-","app","gpui-parallel","rune-parallel","run.py","main.swift","stage.sha256"],
                           cwd=Path(src),stdout=conn,check=True,env=dict(os.environ,COPYFILE_DISABLE="1"))
        sys.exit(proc.wait())
