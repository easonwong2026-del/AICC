#!/bin/bash
set -euo pipefail
TARGET="${1:-dist/mac/AICC.app}"
if [[ -d "$TARGET" ]]; then
    test -s "$TARGET/Contents/Resources/THIRD_PARTY_NOTICES.md"
    test ! -e "$TARGET/Contents/Resources/Python"
    test ! -e "$TARGET/Contents/Resources/Server"
    test ! -e "$TARGET/Contents/Resources/ServerRoot.txt"
    BRIDGE="$TARGET/Contents/Helpers/aicc-bridge"
else
    BRIDGE="$TARGET"
fi
test -x "$BRIDGE"
"$BRIDGE" --version | grep -F "protocol 2"
"$BRIDGE" --self-test
python3 - "$BRIDGE" <<'PY'
import http.client
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import sys
import tempfile
import time

bridge = Path(sys.argv[1]).resolve()
with socket.socket() as listener:
    listener.bind(("127.0.0.1", 0))
    port = listener.getsockname()[1]
with tempfile.TemporaryDirectory() as directory:
    token = secrets.token_urlsafe(32)
    env = dict(HOME=directory, AICC_PARENT_PID=str(os.getpid()), EINK_HOST="127.0.0.1", EINK_PORT=str(port), EINK_DATA_DIR=directory,
               AICC_TOKEN_STDIN="1", AICC_MAGPIE_URL="http://127.0.0.1:1", EINK_DISCOVERY_PORT="0")
    process = subprocess.Popen([str(bridge)], stdin=subprocess.PIPE,
                               stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, env=env)
    try:
        process.stdin.write((token + "\n").encode())
        process.stdin.close()
        for _ in range(50):
            try:
                connection = http.client.HTTPConnection("127.0.0.1", port, timeout=1)
                connection.request("GET", "/api/health/live")
                response = connection.getresponse()
                assert json.loads(response.read())["companion"] is True
                connection.close()
                break
            except OSError:
                time.sleep(.1)
        else:
            raise AssertionError("Bridge did not start")
        for route, headers, expected in [
            ("/api/status", {}, 401),
            ("/api/status", {"Authorization": "Bearer " + token}, 200),
            ("/api/health/ready", {}, 200),
            ("/", {}, 404)]:
            connection = http.client.HTTPConnection("127.0.0.1", port, timeout=2)
            connection.request("GET", route, headers=headers)
            response = connection.getresponse()
            assert response.status == expected, route
            payload = response.read()
            assert token.encode() not in payload
            connection.close()
        print("Bundled bridge: stdin credential, authentication, offline Magpie and no dashboard passed")
    finally:
        process.terminate()
        process.wait(timeout=5)

# A server started inside the App without EINK_DATA_DIR must not write into the
# bundle: that breaks the code signature seal and the Widget extension stops
# loading, which shows up as an empty black desktop widget.  2.12.1 shipped with
# exactly that failure. Only run this case against the actual bundle.
if bridge.parent.parent.name != "Contents" or bridge.parents[2].suffix != ".app":
    sys.exit(0)
with socket.socket() as listener:
    listener.bind(("127.0.0.1", 0))
    port = listener.getsockname()[1]
with tempfile.TemporaryDirectory() as home:
    env = dict(AICC_PARENT_PID=str(os.getpid()), HOME=home, EINK_HOST="127.0.0.1", EINK_PORT=str(port),
               AICC_TOKEN_STDIN="1", AICC_MAGPIE_URL="http://127.0.0.1:1", EINK_DISCOVERY_PORT="0")
    process = subprocess.Popen([str(bridge)], stdin=subprocess.PIPE,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=env)
    try:
        process.stdin.write((secrets.token_urlsafe(32) + "\n").encode())
        process.stdin.close()
        for _ in range(50):
            if process.poll() is not None:
                raise AssertionError("Bridge exited during startup")
            try:
                connection = http.client.HTTPConnection("127.0.0.1", port, timeout=1)
                connection.request("GET", "/api/health/live")
                connection.getresponse().read()
                connection.close()
                break
            except OSError:
                time.sleep(.1)
        else:
            raise AssertionError("Bridge did not start")
        bundle_data = bridge.parents[2] / "data"
        assert not bundle_data.exists(), "Bridge wrote runtime data inside the App bundle"
        assert (Path(home) / "Library/Application Support/AICC-Dashboard/data").is_dir(), \
            "Server did not redirect its data directory when the bundle was the fallback"
        print("Bundled bridge: refuses to write runtime data inside the bundle")
    finally:
        process.terminate()
        process.wait(timeout=5)
PY
