#!/usr/bin/env python3
"""Faux bureau pour essai.sh : répond au vrai xdg-desktop-portal à la place de la personne.

`$XDG_RUNTIME_DIR/bureau` dit quoi répondre : « NŒUD GENRE » (1 écran, 2 fenêtre) ou « annuler ».
« fermer » arrête la session en cours, « Activated ID » et « Deactivated ID » jouent une touche,
« cliquer NUMÉRO » clique sur une notification ; ces ordres-là sont effacés une fois faits. Les raccourcis demandés sont écrits dans `raccourcis`.
"""
import os

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

DOSSIER = os.environ["XDG_RUNTIME_DIR"]
BUREAU = DOSSIER + "/bureau"
IMPL = "org.freedesktop.impl.portal."


def ordre():
    try:
        with open(BUREAU) as f:
            return f.read()
    except FileNotFoundError:
        return ""


class Session(dbus.service.Object):
    @dbus.service.method(IMPL + "Session")
    def Close(self):
        print("session fermée par l'application", flush=True)
        self.remove_from_connection()

    @dbus.service.signal(IMPL + "Session")
    def Closed(self):
        pass


class Raccourcis(dbus.service.Object):
    @dbus.service.method(IMPL + "GlobalShortcuts", in_signature="oosa{sv}", out_signature="ua{sv}")
    def CreateSession(self, poignee, session, app, options):
        print("raccourcis demandés par", repr(str(app)), flush=True)
        Portail.session = Session(self.connection, session)
        Portail.chemin = session
        return dbus.UInt32(0), {}

    @dbus.service.method(IMPL + "GlobalShortcuts", in_signature="ooa(sa{sv})sa{sv}", out_signature="ua{sv}")
    def BindShortcuts(self, poignee, session, raccourcis, fenetre, options):
        if ordre() == "annuler":
            return dbus.UInt32(1), {}
        with open(DOSSIER + "/raccourcis", "w") as f:
            for i, infos in raccourcis:
                f.write(f"{i}|{infos['description']}|{infos.get('preferred_trigger', '')}\n")
        lies = [
            (i, dbus.Dictionary({"description": infos["description"], "trigger_description": "Alt+1"}, signature="sv"))
            for i, infos in raccourcis
        ]
        return dbus.UInt32(0), {"shortcuts": dbus.Array(lies, signature="(sa{sv})")}

    @dbus.service.signal(IMPL + "GlobalShortcuts", signature="osta{sv}")
    def Activated(self, session, raccourci, instant, options):
        pass

    @dbus.service.signal(IMPL + "GlobalShortcuts", signature="osta{sv}")
    def Deactivated(self, session, raccourci, instant, options):
        pass


# Deux classes : les deux portails ont une méthode `CreateSession`.
class Portail(Raccourcis):
    session = None
    chemin = None

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, nom):
        return self.GetAll(interface)[nom]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        u = dbus.UInt32
        if interface == IMPL + "ScreenCast":
            return {"AvailableSourceTypes": u(3), "AvailableCursorModes": u(3), "version": u(5)}
        return {"version": u(1)}

    @dbus.service.method(IMPL + "ScreenCast", in_signature="oosa{sv}", out_signature="ua{sv}")
    def CreateSession(self, poignee, session, app, options):
        print("partage demandé par", repr(str(app)), flush=True)
        Portail.session = Session(self.connection, session)
        return dbus.UInt32(0), {}

    @dbus.service.method(IMPL + "ScreenCast", in_signature="oosa{sv}", out_signature="ua{sv}")
    def SelectSources(self, poignee, session, app, options):
        return dbus.UInt32(0), {}

    @dbus.service.method(IMPL + "ScreenCast", in_signature="oossa{sv}", out_signature="ua{sv}")
    def Start(self, poignee, session, app, fenetre, options):
        if ordre() == "annuler":
            return dbus.UInt32(1), {}
        noeud, genre = map(int, ordre().split())
        flux = dbus.Struct(
            (dbus.UInt32(noeud), dbus.Dictionary({"source_type": dbus.UInt32(genre)}, signature="sv")),
            signature="ua{sv}",
        )
        return dbus.UInt32(0), {"streams": dbus.Array([flux], signature="(ua{sv})")}


class Bulles(dbus.service.Object):
    """Note chaque appel dans `notifications`, une ligne chacun."""

    NOM = "org.freedesktop.Notifications"
    dernier = 0

    def noter(self, *champs):
        with open(DOSSIER + "/notifications", "a") as f:
            f.write("|".join(map(str, champs)) + "\n")

    @dbus.service.method(NOM, out_signature="as")
    def GetCapabilities(self):
        return ["body", "body-markup"]

    @dbus.service.method(NOM, in_signature="susssasa{sv}i", out_signature="u")
    def Notify(self, app, ancien, icone, titre, corps, actions, indices, duree):
        if not ancien:
            Bulles.dernier += 1
        numero = ancien or Bulles.dernier
        self.noter("affiche", numero, app, icone, indices["desktop-entry"], titre, corps)
        return dbus.UInt32(numero)

    @dbus.service.method(NOM, in_signature="u")
    def CloseNotification(self, numero):
        self.noter("ferme", numero)

    @dbus.service.signal(NOM, signature="us")
    def ActivationToken(self, numero, jeton):
        pass

    @dbus.service.signal(NOM, signature="us")
    def ActionInvoked(self, numero, action):
        pass


def surveiller():
    mots = ordre().split()
    if mots and mots[0] in ("Activated", "Deactivated"):
        os.remove(BUREAU)
        getattr(portail, mots[0])(Portail.chemin, mots[1], dbus.UInt64(0), dbus.Dictionary({}, signature="sv"))
    elif mots and mots[0] == "cliquer":
        os.remove(BUREAU)
        bulles.ActivationToken(dbus.UInt32(mots[1]), "jeton-d-essai")
        bulles.ActionInvoked(dbus.UInt32(mots[1]), "default")
    elif mots == ["fermer"] and Portail.session:
        os.remove(BUREAU)
        Portail.session.Closed()
        Portail.session = None
    return True


dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
nom = dbus.service.BusName(IMPL + "desktop.essai", bus)
portail = Portail(bus, "/org/freedesktop/portal/desktop")
nom_bulles = dbus.service.BusName(Bulles.NOM, bus)
bulles = Bulles(bus, "/org/freedesktop/Notifications")
GLib.timeout_add(50, surveiller)
GLib.MainLoop().run()
