#!/usr/bin/env python3
"""A stand-in desktop notification service for tests/smoke.sh, on a private session bus
(dbus-run-session): runs the command it's given, prints each Notify call as a NOTIFYCALL line,
and clicks the first notification (ActivationToken, then ActionInvoked "default")."""
import os
import subprocess
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

NAME = "org.freedesktop.Notifications"


class Server(dbus.service.Object):
    def __init__(self, bus):
        super().__init__(dbus.service.BusName(NAME, bus), "/org/freedesktop/Notifications")
        self.last = 0

    @dbus.service.method(NAME, in_signature="susssasa{sv}i", out_signature="u")
    def Notify(self, app, replaces, icon, summary, body, actions, hints, timeout):
        self.last += 1
        image = hints.get("image-data")
        size = f"{image[0]}x{image[1]}" if image else "none"
        print(f"NOTIFYCALL app={app} urgency={int(hints.get('urgency', -1))} timeout={timeout} "
              f"actions={','.join(actions[::2])} desktop={hints.get('desktop-entry', '')} image={size} "
              f"summary={summary} body={body}", flush=True)
        if self.last == 1:
            GLib.timeout_add(300, self.click, self.last)
        return self.last

    def click(self, id):
        self.ActivationToken(id, "test-token")
        self.ActionInvoked(id, "default")
        return False

    @dbus.service.method(NAME, out_signature="as")
    def GetCapabilities(self):
        return ["actions", "body"]

    @dbus.service.signal(NAME, signature="us")
    def ActivationToken(self, id, token):
        pass

    @dbus.service.signal(NAME, signature="us")
    def ActionInvoked(self, id, action):
        pass


DBusGMainLoop(set_as_default=True)
server = Server(dbus.SessionBus())
loop = GLib.MainLoop()
child = subprocess.Popen(sys.argv[1:])
code = 1


def done(pid, status):
    global code
    code = os.waitstatus_to_exitcode(status)
    loop.quit()


GLib.child_watch_add(GLib.PRIORITY_DEFAULT, child.pid, done)
loop.run()
sys.exit(code)
