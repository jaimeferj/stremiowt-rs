// GNOME's session manager for the sealed desktop, as far as GNOME's own org.freedesktop.ScreenSaver (gsd-screensaver-proxy) needs it.
// Writes in $T/screen.log who keeps the screen on, and when that ends.   gjs session-manager.js <the log>
const { Gio, GLib } = imports.gi;
const log = Gio.File.new_for_path(ARGV[0]);
const note = line => { const out = log.append_to(Gio.FileCreateFlags.NONE, null); out.write_all(line + '\n', null); out.close(null); };
const manager = Gio.DBusExportedObject.wrapJSObject(`<node><interface name="org.gnome.SessionManager">
  <method name="Inhibit"><arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="u" direction="out"/></method>
  <method name="Uninhibit"><arg type="u" direction="in"/></method>
</interface></node>`, {
  last: 0,
  Inhibit(app, _window, reason, flags) { note(`on ${app}: ${reason} (${flags})`); return ++this.last; },
  Uninhibit(cookie) { note('off'); },
});
Gio.bus_own_name(Gio.BusType.SESSION, 'org.gnome.SessionManager', Gio.BusNameOwnerFlags.NONE, bus => manager.export(bus, '/org/gnome/SessionManager'), null, null);
GLib.MainLoop.new(null, false).run();
