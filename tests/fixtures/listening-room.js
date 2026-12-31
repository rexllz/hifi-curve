// Enter through the packaged page, with no desktop output or API.
(async () => {
  function check(ok, message) {
    if (!ok) throw Error(message);
  }
  async function ready() {
    while (by("desk").getAttribute("aria-busy") !== "false") {
      await new Promise(done => setTimeout(done, 25));
    }
    check(!by("listenA").disabled, "playback locked");
  }
  async function compare(a, b, route) {
    by("pair").selectedIndex = menu.findIndex(pair => pair[0] === a && pair[1] === b);
    by("route").selectedIndex = route;
    by("pair").dispatchEvent(new Event("change"));
    await ready();
    check(by("route").selectedIndex === route, "route overridden");
  }
  await ready();
  if (params.has("lang")) {
    check(params.get("compare") === "film" && menuPair().join() === "3,6", "lost EQ and Film");
    check(by("route").selectedIndex === 2 && by("damage").selectedIndex === 1, "lost source or route");
    check(by("meter").textContent.includes("90.3 ms"), "missing Film delay");
    dump("ROOM pass\n");
    return;
  }

  const cut = by("cut");
  check(!by("trim").hidden && !by("blind").disabled, "expected a long, distinct comparison");
  for (const t of [2, 0]) {
    cut.value = t;
    cut.dispatchEvent(new Event("input"));
  }
  // A round trip does not have to fire change.
  check(!by("listenA").disabled && !by("blind").disabled, "round trip locked playback");
  cut.value = 3;
  cut.dispatchEvent(new Event("change"));
  await ready();
  check(by("timeStart").textContent.startsWith("0:03.0"), "excerpt did not move");

  for (const route of [2, 3]) {
    await compare(4, 1, route);
    check(identical(stems.A.buf, stems.B.buf) && by("blind").disabled, "mixed or unknown source changed");
    check(!by("sideA").hidden && by("dutyA").textContent === "0.0%" && by("duty").textContent === "0.0%", "held activity");
    check(by("meter").textContent.match(/5\.0 ms/g)?.length === 2, "missing delay");
  }
  await compare(4, 1, 0);
  // The Classic gate may stay dry on a 10 kHz cutoff. Both readings must be real.
  check(stems.A.stats[2] >= 0 && stems.B.stats[2] > 0 && !by("blind").disabled, "no wired activity");
  check(by("dutyLabelA").textContent === "A · Air" && by("dutyLabel").textContent === "B · Air+", "mode labels");

  // Fail the first unlock. A second attempt must get a fresh context.
  let attempts = 0, closed = 0;
  const offsets = [];
  window.AudioContext = class {
    constructor() {
      const output = new OfflineAudioContext(2, 1, 48000);
      this.state = ++attempts === 1 ? "suspended" : "running";
      this.destination = output.destination;
      this.currentTime = 0;
      this.createGain = () => output.createGain();
      this.createBufferSource = () => {
        const source = output.createBufferSource();
        source.start = (_, offset) => offsets.push(offset);
        source.stop = () => {};
        return source;
      };
    }
    async resume() { throw Error("test failure"); }
    async close() { closed++; }
  };
  await play("A");
  check(closed === 1 && by("message").textContent, "failed context kept");
  await play("A");
  await play("A");
  check(attempts === 2 && offsets.join() === "0,0" && !by("message").textContent, "replay failed");
  stop();
  by("damage").selectedIndex = 1;
  await compare(3, 6, 2);
  by("lang").click();
})().catch(e => dump("ROOM " + e.message + "\n"));
