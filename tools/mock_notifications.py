#!/usr/bin/env python3
"""A stand-in for the freedesktop notification service.

The UI harness runs its own session bus with no notification daemon, so a check
that a reminder really reaches the desktop would have nothing to talk to. This
service owns org.freedesktop.Notifications on that bus and appends every Notify
call to a JSON-lines file, so the test can assert what the user would have seen.
"""

import json
import os
import sys

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib  # noqa: E402

XML = """
<node>
  <interface name="org.freedesktop.Notifications">
    <method name="Notify">
      <arg type="s" direction="in"/>
      <arg type="u" direction="in"/>
      <arg type="s" direction="in"/>
      <arg type="s" direction="in"/>
      <arg type="s" direction="in"/>
      <arg type="as" direction="in"/>
      <arg type="a{sv}" direction="in"/>
      <arg type="i" direction="in"/>
      <arg type="u" direction="out"/>
    </method>
    <method name="CloseNotification">
      <arg type="u" direction="in"/>
    </method>
    <method name="GetCapabilities">
      <arg type="as" direction="out"/>
    </method>
    <method name="GetServerInformation">
      <arg type="s" direction="out"/>
      <arg type="s" direction="out"/>
      <arg type="s" direction="out"/>
      <arg type="s" direction="out"/>
    </method>
  </interface>
</node>
"""

LOG = os.environ["NOTIFY_LOG"]
STATE = {"last": 0}


def record(entry):
    with open(LOG, "a", encoding="utf-8") as handle:
        handle.write(json.dumps(entry) + "\n")


def on_call(_connection, _sender, _path, _interface, method, params, invocation):
    if method == "Notify":
        app_name, replaces, icon, summary, body, _actions, _hints, _timeout = params.unpack()
        STATE["last"] = replaces or STATE["last"] + 1
        record(
            {
                "app_name": app_name,
                "icon": icon,
                "summary": summary,
                "body": body,
                "id": STATE["last"],
            }
        )
        invocation.return_value(GLib.Variant("(u)", (STATE["last"],)))
    elif method == "GetCapabilities":
        invocation.return_value(GLib.Variant("(as)", (["body", "icon-static"],)))
    elif method == "GetServerInformation":
        invocation.return_value(
            GLib.Variant("(ssss)", ("AlpaCanvas test service", "AlpaCanvas", "1.0", "1.2"))
        )
    else:
        invocation.return_value(None)
    return None


def main():
    node = Gio.DBusNodeInfo.new_for_xml(XML)
    connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)
    connection.register_object(
        "/org/freedesktop/Notifications", node.interfaces[0], on_call, None, None
    )
    Gio.bus_own_name_on_connection(
        connection,
        "org.freedesktop.Notifications",
        Gio.BusNameOwnerFlags.NONE,
        None,
        None,
    )
    print("notification service ready", flush=True)
    GLib.MainLoop().run()


if __name__ == "__main__":
    main()
