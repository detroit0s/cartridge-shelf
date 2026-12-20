"""Serve this folder and accept POST /save?name=<file>.glb to write an exported model here.

Run: python serve.py [port]   (any Python 3; KiCad's bundled one works)
"""
import http.server, os, re, sys, urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))


class Handler(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=HERE, **k)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def do_POST(self):
        url = urllib.parse.urlparse(self.path)
        name = urllib.parse.parse_qs(url.query).get("name", [""])[0]
        if url.path != "/save" or not re.fullmatch(r"[\w.-]+\.(glb|stl)", name):
            self.send_error(400, "bad request")
            return
        size = int(self.headers.get("Content-Length", 0))
        if size <= 0 or size > 64 * 1024 * 1024:
            self.send_error(413, "bad size")
            return
        with open(os.path.join(HERE, name), "wb") as f:
            f.write(self.rfile.read(size))
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"ok")


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8765
    http.server.ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
