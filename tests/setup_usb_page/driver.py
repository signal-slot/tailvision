"""Drives web/index.html in headless Chromium over a scripted fake
navigator.serial (plan #625, item page-lock). Usage: driver.py <page.html>.
Exit 0 when every case passes. No real names, addresses or codes: the unit is
"tailvision-test", the code ABCD-EFGH."""
import asyncio, json, sys
from playwright.async_api import async_playwright

URL = "https://signal-slot.github.io/tailvision/"
CODE = "ABCD-EFGH"

# The fake unit lives in the page: it answers each JSON line from `mode`.
FAKE = r"""
(() => {
  window.__sent = [];
  window.__unit = { mode: 'locked', wrong: 0, retry: 3 };
  const open = () => ({ ok: true, state: { product: 'tailvision', version: '0', hostname: 'tailvision-test',
    wifi: { state: 'connected', ssid: 'example-wifi', ip: '192.0.2.5' }, tailscale: { running: true, dns_name: 'tailvision-test.<tailnet>' },
    mcp_add: 'claude mcp add --transport http tailvision-test http://tailvision-test/mcp', ...(window.__unit.extra || {}) } });
  const locked = () => ({ ok: true, product: 'tailvision', name: 'tailvision-test', version: '0', set_up: true, locked: true,
    wifi_connected: true, tailscale_connected: false });
  function answer(req) {
    const u = window.__unit;
    if (req.cmd === 'unlock') {
      if (req.code === 'ABCD-EFGH') { u.mode = 'open'; return { ok: true }; }
      u.wrong++;
      return { ok: false, reason: 'wrong_code', retry_after_s: u.retry, error: 'wrong code' };
    }
    if (u.mode === 'locked') return req.cmd === 'status' ? locked()
      : { ok: false, reason: 'locked', error: 'the unit is locked' };
    if (req.cmd === 'status') return open();
    if (req.cmd === 'scan') return { ok: true, networks: [] };
    return { ok: false, error: 'unsupported' };
  }
  let ctl;
  const readable = new ReadableStream({ start(c) { ctl = c; } });
  const port = {
    readable, writable: new WritableStream({ write(chunk) {
      for (const line of new TextDecoder().decode(chunk).split('\n').filter(Boolean)) {
        const req = JSON.parse(line); window.__sent.push(req);
        const r = answer(req); if (req.id !== undefined) r.id = req.id;
        ctl.enqueue(new TextEncoder().encode(JSON.stringify(r) + '\n'));
      }
    } }),
    open: async () => {}, close: async () => {},
  };
  const ser = new EventTarget();
  ser.requestPort = async () => port;
  Object.defineProperty(navigator, 'serial', { value: ser, configurable: true });
})();
"""

results = []
def check(name, ok, detail=""):
    results.append(ok)
    print(("PASS " if ok else "FAIL ") + name + ("  " + detail if detail and not ok else ""))

async def new_page(browser, html, mode, extra=None, retry=3):
    ctx = await browser.new_context(locale="en-US")
    page = await ctx.new_page()
    violations = []
    page.on("console", lambda m: violations.append(m.text) if "Content Security Policy" in m.text or "Refused to" in m.text else None)
    async def route(r):
        if r.request.url == URL:
            await r.fulfill(body=html, content_type="text/html")
        else:
            await r.abort()
    await ctx.route("**/*", route)
    await page.add_init_script(FAKE + "window.__unit.mode=%s;window.__unit.extra=%s;window.__unit.retry=%d;" % (json.dumps(mode), json.dumps(extra or {}), retry))
    await page.goto(URL)
    return ctx, page, violations

async def main(path):
    html = open(path, encoding="utf-8").read()
    async with async_playwright() as pw:
        browser = await pw.chromium.launch()
        # L1 locked: prompt, reduced status, no login link, no storage
        ctx, page, v = await new_page(browser, html, "locked")
        await page.click("#connect")
        await page.wait_for_selector("#s-lock:not([hidden])")
        txt = await page.inner_text("#s-lock")
        check("L1 locked: prompt shown", await page.is_visible("#code"))
        check("L1 code field masked, autocomplete off", await page.eval_on_selector("#code", "e => e.type==='password' && e.autocomplete==='off' && e.getAttribute('autocapitalize')==='off' && e.getAttribute('spellcheck')==='false'"))
        check("L1 reduced status (Wi-Fi yes, Tailscale no)", "Wi-Fi: yes" in txt and "Tailscale: no" in txt, txt)
        check("L1 mentions usb-setup and the tailnet page", "usb-setup" in txt and "http://tailvision-test/" in txt, txt)
        check("L1 no login link, steps off", not await page.is_visible("#login") and await page.evaluate("['s-wifi','s-name','s-ts','s-done'].every(s => document.getElementById(s).classList.contains('off'))"))
        sent = await page.evaluate("__sent.map(r => r.cmd)")
        check("L1 no scan sent while locked", "scan" not in sent, str(sent))
        check("L1 no storage used", await page.evaluate("localStorage.length===0 && sessionStorage.length===0 && document.cookie===''"))
        # L2 wrong code: wait shown, retry disabled
        await page.fill("#code", "WRNG-CODE")
        await page.click("#unlock")
        await page.wait_for_function("() => document.querySelector('#lock-msg').textContent.includes('Try again in')")
        check("L2 wrong code: wait shown", "Try again in" in await page.inner_text("#lock-msg"))
        check("L2 retry disabled during the wait", await page.is_disabled("#unlock"))
        check("L2 code field cleared", await page.input_value("#code") == "")
        await page.wait_for_function("() => !document.querySelector('#unlock').disabled", timeout=8000)
        check("L2 retry enabled after retry_after_s", True)
        # L3 right code (typed with spaces: trimmed, sent as typed)
        await page.fill("#code", "  " + CODE + " ")
        await page.click("#unlock")
        await page.wait_for_selector("#s-lock", state="hidden")
        sent = await page.evaluate("__sent.filter(r => r.cmd==='unlock').map(r => r.code)")
        check("L3 right code sent trimmed", sent[-1] == CODE, str(sent))
        check("L3 continues: name and Wi-Fi steps open", not await page.eval_on_selector("#s-name", "e=>e.classList.contains('off')"))
        check("L3 no storage used", await page.evaluate("localStorage.length===0 && sessionStorage.length===0 && document.cookie===''"))
        check("L3 no CSP violations", not v, str(v))
        await ctx.close()
        # L4 refused command shows the prompt: open page, then unit relocks
        ctx, page, v = await new_page(browser, html, "open")
        await page.click("#connect")
        await page.wait_for_selector("#s-name:not(.off)")
        await page.evaluate("__unit.mode='locked'")
        await page.click("#wifi-change")
        await page.wait_for_selector("#s-lock:not([hidden])")
        check("L4 reason locked on a refused command shows the prompt", await page.is_visible("#code"))
        await ctx.close()
        # L5 just set up: setup_code shown once
        ctx, page, v = await new_page(browser, html, "open", {"setup_code": CODE})
        await page.click("#connect")
        await page.wait_for_selector("#code-box:not([hidden])")
        check("L5 setup code shown", await page.inner_text("#setup-code") == CODE)
        note = await page.inner_text("#code-box")
        check("L5 note: keep it, tailnet page shows it again", "Keep this code" in note and "tailnet" in note, note)
        check("L5 no storage used", await page.evaluate("localStorage.length===0 && sessionStorage.length===0 && document.cookie===''"))
        check("L5 no CSP violations", not v, str(v))
        await ctx.close()
        await browser.close()
    return all(results)

sys.exit(0 if asyncio.run(main(sys.argv[1])) else 1)
