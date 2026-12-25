"""Le faux Internet de l'essai : un serveur STUN, et le site qui sert livekit-client."""
import http.server
import socket
import ssl
import struct
import threading


def stun():
    prise = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    prise.bind(("203.0.113.2", 3478))
    while True:
        requete, (ip, port) = prise.recvfrom(1500)
        if len(requete) < 20 or requete[:2] != b"\x00\x01":
            continue
        magie = requete[4:8]
        adresse = bytes(a ^ b for a, b in zip(socket.inet_aton(ip), magie))
        attribut = struct.pack("!HHBBH", 0x0020, 8, 0, 1, port ^ 0x2112) + adresse
        entete = b"\x01\x01" + struct.pack("!H", len(attribut)) + requete[4:20]
        prise.sendto(entete + attribut, (ip, port))


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        with open("/essai/livekit-client.umd.js", "rb") as fichier:
            corps = fichier.read()
        self.send_response(200)
        self.send_header("Content-Type", "text/javascript")
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Content-Length", str(len(corps)))
        self.end_headers()
        self.wfile.write(corps)

    def log_message(self, *_):
        pass


threading.Thread(target=stun, daemon=True).start()
site = http.server.ThreadingHTTPServer(("203.0.113.2", 443), Site)
contexte = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
contexte.load_cert_chain("/tmp/site.crt", "/tmp/site.key")
site.socket = contexte.wrap_socket(site.socket, server_side=True)
site.serve_forever()
