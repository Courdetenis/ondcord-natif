#!/usr/bin/env python3
"""Faux bureau pour essai.sh : répond au vrai xdg-desktop-portal à la place de la personne.

`$XDG_RUNTIME_DIR/bureau` dit quoi répondre : « NŒUD GENRE » (1 écran, 2 fenêtre), « annuler », ou
« fermer » pour arrêter le partage en cours.
"""
import os

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

BUREAU = os.environ["XDG_RUNTIME_DIR"] + "/bureau"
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


class Portail(dbus.service.Object):
    session = None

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


def surveiller():
    if ordre() == "fermer" and Portail.session:
        os.remove(BUREAU)
        Portail.session.Closed()
        Portail.session = None
    return True


dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
nom = dbus.service.BusName(IMPL + "desktop.essai", bus)
Portail(bus, "/org/freedesktop/portal/desktop")
GLib.timeout_add(50, surveiller)
GLib.MainLoop().run()
