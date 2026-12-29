// Fake WebSerial for web/index.html, injected with page.add_init_script.
// Bytes the page writes go to window.__fakeWrite(portId, base64) (a
// Playwright binding: the Python driver relays them to the pty, or to a
// scripted rogue unit). The driver pushes the unit's bytes back with
// __fake.push(portId, base64). Models Chrome's SerialPort rules that matter
// to the page: open() on an open port rejects InvalidStateError; close()
// rejects while its readable or writable is locked; a lost device errors the
// readable with NetworkError and fires 'disconnect' (target = the port) at
// the port and at navigator.serial.
(() => {
  const F = window.__fake = {
    ports: {}, picker: 'p1', filters: null, opens: [], closes: [], violations: [], openError: null,
  };
  document.addEventListener('securitypolicyviolation',
    e => F.violations.push(`${e.violatedDirective} ${e.blockedURI} ${e.sourceFile}:${e.lineNumber}`));
  const serial = new EventTarget();
  class FakePort extends EventTarget {
    constructor(id) { super(); this.id = id; this.isOpen = false; this.gone = false; this.readable = null; this.writable = null; this._c = null; }
    getInfo() { return { usbVendorId: 0x1d6b, usbProductId: 0x0104 }; }
    async open(o) {
      if (this.gone) throw new DOMException('The device has been lost.', 'NetworkError');
      if (this.isOpen) throw new DOMException('The port is already open.', 'InvalidStateError');
      if (F.openError) throw new DOMException(F.openError, 'NetworkError');
      this.isOpen = true; F.opens.push({ id: this.id, baudRate: o && o.baudRate });
      const self = this;
      this.readable = new ReadableStream({ start(c) { self._c = c; }, cancel() { self._c = null; } });
      this.writable = new WritableStream({
        async write(chunk) {
          if (!self.isOpen || self.gone) throw new DOMException('The device has been lost.', 'NetworkError');
          let s = ''; for (const b of chunk) s += String.fromCharCode(b);
          await window.__fakeWrite(self.id, btoa(s));
        },
      });
    }
    async close() {
      if (!this.isOpen) throw new DOMException('The port is already closed.', 'InvalidStateError');
      if (this.readable && this.readable.locked) throw new TypeError("Failed to execute 'close' on 'SerialPort': Cannot cancel a locked stream");
      if (this.writable && this.writable.locked) throw new TypeError("Failed to execute 'close' on 'SerialPort': Cannot abort a locked stream");
      this.isOpen = false; this.readable = null; this.writable = null; this._c = null; F.closes.push(this.id);
    }
  }
  const port = id => (F.ports[id] = F.ports[id] || new FakePort(id));
  F.port = port;
  F.push = (id, b64) => {
    const p = F.ports[id]; if (!p || !p._c) return false;
    const s = atob(b64); const u = new Uint8Array(s.length);
    for (let i = 0; i < s.length; i++) u[i] = s.charCodeAt(i);
    try { p._c.enqueue(u); return true; } catch { return false; }
  };
  // The unit's side ends the stream (port closed under the page).
  F.end = id => { const p = F.ports[id]; if (p && p._c) { try { p._c.close(); } catch {} p._c = null; } };
  // A non-fatal read error (Chrome: BreakError, FramingError, ...): the
  // port stays open.
  F.readError = id => { const p = F.ports[id]; if (p && p._c) { try { p._c.error(new DOMException('Break received', 'BreakError')); } catch {} p._c = null; } };
  F.unplug = id => {
    const p = F.ports[id]; if (!p) return;
    p.gone = true;
    if (p._c) { try { p._c.error(new DOMException('The device has been lost.', 'NetworkError')); } catch {} p._c = null; }
    p.dispatchEvent(new Event('disconnect'));
    const e = new Event('disconnect'); Object.defineProperty(e, 'target', { get: () => p });
    serial.dispatchEvent(e);
  };
  serial.requestPort = async (o) => {
    F.filters = o && o.filters;
    if (F.picker === null) throw new DOMException('No port selected by the user.', 'NotFoundError');
    return port(F.picker);
  };
  serial.getPorts = async () => Object.values(F.ports).filter(p => !p.gone);
  Object.defineProperty(Navigator.prototype, 'serial', { get: () => serial, configurable: true });
})();
