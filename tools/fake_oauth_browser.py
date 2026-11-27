#!/usr/bin/env python3
"""Test helper: simulate the browser half of the OAuth loopback flow.

Used by CI and local smoke tests. It reads the authorization URL, extracts the
registered redirect URI and state, and calls the local callback with a fake
authorization code.
"""

import sys
import urllib.parse
import urllib.request

if len(sys.argv) != 2:
    raise SystemExit("usage: fake_oauth_browser.py <authorize-url>")

url = sys.argv[1]
query = urllib.parse.parse_qs(urllib.parse.urlparse(url).query)
redirect = query["redirect_uri"][0].replace("localhost", "127.0.0.1")
state = query["state"][0]
callback = f"{redirect}?code=mock-code&state={state}"
with urllib.request.urlopen(callback, timeout=10) as response:
    response.read()
