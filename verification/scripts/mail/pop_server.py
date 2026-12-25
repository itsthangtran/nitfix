"""A mail server for one test account inside the guest. Serves fixed messages, accepts any password."""
import socketserver

MESSAGES = [
    "\r\n".join([
        "From: Sender <sender@example.com>", "To: probe@example.com", f"Subject: {subject}",
        "Date: Fri, 25 Dec 2026 09:00:00 +0000", f"Message-ID: <{key}>",
        "MIME-Version: 1.0", "Content-Type: text/plain; charset=utf-8", "", f"Body of {subject}", ""])
    for subject, key in (("Nitfix first & <second>", "nitfix+one/2@example.com"), ("Nitfix other", "nitfix-two@example.com"))
]


class Session(socketserver.StreamRequestHandler):
    def say(self, *lines):
        self.wfile.write("".join(line + "\r\n" for line in lines).encode())

    def handle(self):
        self.say("+OK ready")
        for raw in self.rfile:
            command, *rest = raw.decode(errors="replace").split() or [""]
            command, number = command.upper(), int(rest[0]) if rest and rest[0].isdigit() else 0
            picked = [(n, text) for n, text in enumerate(MESSAGES, 1) if number in (0, n)]
            if command == "CAPA": self.say("+OK", "USER", "UIDL", "TOP", ".")
            elif command in ("USER", "PASS", "NOOP", "DELE", "RSET"): self.say("+OK")
            elif command == "STAT": self.say(f"+OK {len(MESSAGES)} {sum(map(len, MESSAGES))}")
            elif command in ("LIST", "UIDL"):
                rows = [f"{n} {len(text) if command == 'LIST' else f'uid{n}'}" for n, text in picked]
                self.say(*([f"+OK {rows[0]}"] if number else ["+OK", *rows, "."]))
            elif command in ("RETR", "TOP"): self.say("+OK", *picked[0][1].split("\r\n"), ".")
            elif command == "QUIT":
                self.say("+OK bye")
                return
            else: self.say("-ERR unknown")


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = daemon_threads = True


if __name__ == "__main__":
    Server(("127.0.0.1", 11110), Session).serve_forever()
