"""Présence et exclusion avec le vrai LiveKit : deux personnes, chacune dans un Chromium.

docker run --rm --shm-size 512m ondcord-essai-box python3 /essai/vocal.py
"""
import json
import os
import secrets
import signal
import subprocess
import time
import urllib.error
import urllib.request

from selenium import webdriver

API = "http://127.0.0.1:8080/api/v1"
CODE = secrets.token_hex(8)
ENV = os.environ | {
    "ONDCORD_ECOUTE": "127.0.0.1:8080",
    "ONDCORD_DONNEES": "/tmp/donnees",
    "ONDCORD_CODE_ACCES": CODE,
    "LIVEKIT_URL_PUBLIQUE": "ws://127.0.0.1:7880",
    "LIVEKIT_CLE": "ondcord",
    "LIVEKIT_SECRET": secrets.token_hex(32),
}
ENV["LIVEKIT_KEYS"] = "ondcord: " + ENV["LIVEKIT_SECRET"]


def appeler(jeton, methode, chemin, corps=None):
    requete = urllib.request.Request(
        API + chemin,
        json.dumps(corps).encode(),
        {
            "Authorization": f"Bearer {jeton}",
            "Content-Type": "application/json",
            "OndCord-Protocole": "3",
        },
        method=methode,
    )
    with urllib.request.urlopen(requete, timeout=20) as reponse:
        return json.loads(reponse.read() or "null")


def compte(pseudo):
    mdp = secrets.token_hex(12)
    commande = ["ondcord-serveur", "admin", "creer", pseudo]
    subprocess.run(commande, input=mdp + "\n", text=True, check=True, env=ENV)
    return appeler("", "POST", "/connexion", {"pseudo": pseudo, "mot_de_passe": mdp})


def attendre(quoi, test, delai=10):
    debut = time.monotonic()
    while not test():
        assert time.monotonic() - debut < delai, f"{quoi} : toujours pas après {delai} s"
        time.sleep(0.05)
    print(f"ok  {quoi} ({time.monotonic() - debut:.1f} s)", flush=True)


class Navigateur:
    def __init__(self):
        options = webdriver.ChromeOptions()
        for option in ("--headless=new", "--no-sandbox", "--disable-dev-shm-usage"):
            options.add_argument(option)
        service = webdriver.ChromeService("/usr/bin/chromedriver")
        self.page = webdriver.Chrome(options, service)
        self.page.get("file:///essai/")
        with open("/essai/livekit-client.umd.js") as source:
            self.page.execute_script(source.read() + "\nwindow.LK = LivekitClient; window.salons = {};")

    def entrer(self, acces, nom="a"):
        """Rend None, ou l'erreur de connexion."""
        return self.page.execute_async_script(
            """const [url, jeton, nom, fin] = arguments;
            const salon = window.salons[nom] = new LK.Room();
            salon.connect(url, jeton, { maxRetries: 0 }).then(() => fin(null), (e) => fin(e.message));""",
            acces["url"], acces["jeton"], nom,
        )

    def etat(self, nom="a"):
        return self.page.execute_script("return window.salons[arguments[0]].state", nom)

    def autres(self, nom="a"):
        return self.page.execute_script(
            "return window.salons[arguments[0]].remoteParticipants.size", nom
        )

    def sortir(self, nom="a"):
        self.page.execute_async_script(
            "window.salons[arguments[0]].disconnect().then(() => arguments[1]())", nom
        )


def lancer_livekit():
    commande = ["livekit-server", "--config-body", CONFIGURATION]
    return subprocess.Popen(commande, env=ENV, stdout=journal, stderr=journal)


def usage(processus):
    """Mémoire en Mio, et processeur en % d'un cœur sur 20 secondes."""
    def tics():
        with open(f"/proc/{processus.pid}/stat") as stat:
            champs = stat.read().rsplit(")", 1)[1].split()
        return int(champs[11]) + int(champs[12])

    avant = tics()
    time.sleep(20)
    cpu = (tics() - avant) / os.sysconf("SC_CLK_TCK") / 20 * 100
    with open(f"/proc/{processus.pid}/status") as etat:
        memoire = next(int(l.split()[1]) for l in etat if l.startswith("VmRSS"))
    return f"{memoire / 1024:.1f} Mio, {cpu:.2f} %"


CONFIGURATION = """
port: 7880
bind_addresses: ["127.0.0.1"]
rtc: { udp_port: 7882, tcp_port: 7881, use_external_ip: false }
room: { auto_create: true, empty_timeout: 60, max_participants: 10 }
webhook: { api_key: ondcord, urls: ["http://127.0.0.1:8080/webhooks/livekit"] }
"""
os.makedirs("/tmp/donnees")
journal = open("/tmp/journal", "w")
livekit = lancer_livekit()
serveur = subprocess.Popen(["ondcord-serveur"], env=ENV, stdout=journal, stderr=journal)
try:
    def pret():
        try:
            for adresse in ("http://127.0.0.1:8080/sante", "http://127.0.0.1:7880/"):
                urllib.request.urlopen(adresse, timeout=1).close()
            return True
        except OSError:
            return False

    attendre("serveur et LiveKit prêts", pret, 30)
    print("au repos : serveur", usage(serveur), flush=True)
    print("au repos : LiveKit", usage(livekit), flush=True)
    alice, bob = compte("alice"), compte("bob")
    ja, jb = alice["jeton"], bob["jeton"]
    nouveau = {"nom": "Raclette", "image": "fromage", "ambiance": "cassis", "inviter": []}
    ici = appeler(ja, "POST", "/serveurs", nouveau)["id"]
    invitation = {"utilisations": None, "duree_s": None}
    code = appeler(ja, "POST", f"/serveurs/{ici}/invitations", invitation)["code"]
    appeler(jb, "POST", f"/invitations/{code}")
    genre = {"type": "vocal", "decor": "campement"}
    b = appeler(ja, "POST", f"/serveurs/{ici}/salons", {"nom": "Autre", "genre": genre})["id"]
    a = next(
        s["id"] for s in appeler(ja, "GET", "/etat")["salons"]
        if s["genre"]["type"] == "vocal" and s["id"] != b
    )
    acces = lambda jeton, salon: appeler(jeton, "POST", f"/salons/{salon}/vocal")
    presents = lambda jeton=ja: {
        (v["utilisateur"], v["salon"]) for v in appeler(jeton, "GET", "/etat")["vocaux"]
    }
    ia, ib = alice["utilisateur"]["id"], bob["utilisateur"]["id"]

    chez_alice, chez_bob = Navigateur(), Navigateur()
    assert chez_alice.entrer(acces(ja, a)) is None
    attendre("Alice est présente", lambda: presents() == {(ia, a)})
    ancien = acces(jb, a)
    assert chez_bob.entrer(ancien) is None
    attendre("Bob aussi, et ils se voient", lambda: presents() == {(ia, a), (ib, a)}
             and chez_alice.autres() == chez_bob.autres() == 1)

    essai = Navigateur()
    assert essai.entrer(acces(CODE, a)) is None
    time.sleep(1)
    assert essai.autres() == 0 and len(presents()) == 2
    print("ok  le code d'essai ouvre un autre salon, sans présence")

    # A, B, A, sans attendre et sans raccrocher : la dernière demande gagne, les autres tombent.
    for nom, salon in (("b", b), ("c", a)):
        assert chez_alice.entrer(acces(ja, salon), nom) is None
    attendre("Alice change deux fois de salon", lambda: presents() == {(ia, a), (ib, a)}
             and chez_alice.etat("a") == chez_alice.etat("b") == "disconnected"
             and chez_alice.etat("c") == "connected")
    time.sleep(2)
    assert chez_alice.etat("c") == "connected" and presents() == {(ia, a), (ib, a)}

    appeler(ja, "DELETE", f"/serveurs/{ici}/membres/{ib}")
    attendre("Bob, exclu, est coupé", lambda: chez_bob.etat() == "disconnected"
             and presents() == {(ia, a)})
    refus = chez_bob.entrer(ancien, "retour")
    attendre("son ancien jeton ne le ramène pas", lambda: chez_bob.etat("retour") == "disconnected")
    print("    réponse de LiveKit :", refus)
    assert presents() == {(ia, a)}
    try:
        acces(jb, a)
        raise AssertionError("Bob obtient encore un jeton")
    except urllib.error.HTTPError as erreur:
        assert erreur.code == 404
    # Une seconde de décalage au plus : un jeton neuf doit marcher aussitôt après une invitation.
    appeler(jb, "POST", f"/invitations/{appeler(ja, 'POST', f'/serveurs/{ici}/invitations', invitation)['code']}")
    neuf = chez_bob.entrer(acces(jb, a), "reinvite")
    assert neuf is None, neuf
    time.sleep(2)
    assert presents() == {(ia, a), (ib, a)}, presents()
    print("ok  réinvité, Bob revient aussitôt")

    chez_bob.sortir("reinvite")
    attendre("Bob part", lambda: presents() == {(ia, a)})
    livekit.send_signal(signal.SIGKILL)
    livekit.wait()
    # Partie pendant la panne : aucun webhook ne le dira.
    chez_alice.sortir("c")
    assert presents() == {(ia, a)}
    livekit = lancer_livekit()
    attendre("après une panne de LiveKit, la présence se corrige", lambda: presents() == set(), 45)
    assert chez_alice.entrer(acces(ja, a), "c") is None
    attendre("Alice revient", lambda: presents() == {(ia, a)})
    print("une personne en vocal : serveur", usage(serveur), flush=True)
    appeler(ja, "DELETE", "/session")
    attendre("déconnectée, Alice est coupée", lambda: chez_alice.etat("c") == "disconnected")
    print("Tout est bon.")
except BaseException:
    for navigateur in (chez_alice, chez_bob):
        print(navigateur.page.execute_script(
            "return Object.entries(window.salons).map(([n, s]) => [n, s.state])"))
    print(presents())
    journal.flush()
    subprocess.run(["tail", "-n", "60", "/tmp/journal"])
    raise
finally:
    subprocess.run(["pkill", "chromium"])
    serveur.terminate()
    livekit.kill()
