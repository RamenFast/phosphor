#!/usr/bin/python3
# A silent MPRIS player for the stage's private bus (B2 proof, 2026-12-08). It plays nothing:
# it only answers the properties a scope reads (Identity, PlaybackStatus, Metadata with a file:// cover).
# Usage: mock-mpris.py <cover.png> [status]
import sys
import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ROOT = "org.mpris.MediaPlayer2"
PLAYER = "org.mpris.MediaPlayer2.Player"
PROPS = "org.freedesktop.DBus.Properties"
cover = sys.argv[1]
status = sys.argv[2] if len(sys.argv) > 2 else "Playing"


class Mock(dbus.service.Object):
    def __init__(self, bus):
        super().__init__(bus, "/org/mpris/MediaPlayer2")
        self.props = {
            ROOT: {
                "Identity": "Mockplay", "DesktopEntry": "mockplay",
                "CanQuit": False, "CanRaise": False, "HasTrackList": False,
                "SupportedUriSchemes": dbus.Array([], signature="s"),
                "SupportedMimeTypes": dbus.Array([], signature="s"),
            },
            PLAYER: {
                "PlaybackStatus": status, "LoopStatus": "None", "Rate": 1.0, "Shuffle": False,
                "Metadata": dbus.Dictionary({
                    "mpris:trackid": dbus.ObjectPath("/mock/track/1"),
                    "mpris:length": dbus.Int64(200_000_000),
                    "mpris:artUrl": "file://" + cover,
                    "xesam:title": "galore",
                    "xesam:artist": dbus.Array(["Oklou"], signature="s"),
                    "xesam:album": "choke enough",
                }, signature="sv"),
                "Volume": 1.0, "Position": dbus.Int64(42_000_000),
                "MinimumRate": 1.0, "MaximumRate": 1.0,
                "CanGoNext": True, "CanGoPrevious": True, "CanPlay": True,
                "CanPause": True, "CanSeek": False, "CanControl": True,
            },
        }

    @dbus.service.method(PROPS, in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        return self.props[iface][name]

    @dbus.service.method(PROPS, in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self.props.get(iface, {})

    @dbus.service.method(PROPS, in_signature="ssv")
    def Set(self, iface, name, value):
        self.props[iface][name] = value

    @dbus.service.signal(PROPS, signature="sa{sv}as")
    def PropertiesChanged(self, iface, changed, invalidated):
        pass

    def _status(self, new):
        self.props[PLAYER]["PlaybackStatus"] = new
        print("status ->", new, flush=True)
        self.PropertiesChanged(PLAYER, {"PlaybackStatus": new}, [])

    @dbus.service.method(PLAYER)
    def PlayPause(self):
        self._status("Paused" if self.props[PLAYER]["PlaybackStatus"] == "Playing" else "Playing")

    @dbus.service.method(PLAYER)
    def Play(self):
        self._status("Playing")

    @dbus.service.method(PLAYER)
    def Pause(self):
        self._status("Paused")

    @dbus.service.method(PLAYER)
    def Stop(self):
        self._status("Stopped")

    @dbus.service.method(PLAYER)
    def Next(self):
        print("next", flush=True)

    @dbus.service.method(PLAYER)
    def Previous(self):
        print("previous", flush=True)

    @dbus.service.method(ROOT)
    def Raise(self):
        pass


DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName("org.mpris.MediaPlayer2.mockplay", bus)
mock = Mock(bus)
print("mockplay up on", bus.get_unique_name(), flush=True)
GLib.MainLoop().run()
