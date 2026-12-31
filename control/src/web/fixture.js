"use strict";
// Loaded only by the optional Rust test. Synthetic status replies replace
// all network actions. The panel script, markup and styles are unmodified.
(() => {
  const get = id => document.getElementById(id);
  const expected = (condition, message) => { if (!condition) throw Error(message); };
  let reply = mockSample, offline = false;
  const changes = [];
  const ready=window.fetch.bind(window);
  window.fetch = async path => {
    if (offline) throw new TypeError("test outage");
    if (path !== "/api/status") changes.push(path);
    return new Response(JSON.stringify(reply));
  };
  async function applied() {
    for (let i=0;i<100 && get("volume").disabled;i++) {
      await new Promise(resolve=>setTimeout(resolve,10));
    }
    expected(!get("volume").disabled,"request did not finish");
  }

  async function check() {
    expected(!location.hash && (await ready("/ready",{method:"POST",headers:{"X-Session":key}})).ok,"launch handoff failed");
    await request();
    const picked = () => [...document.querySelectorAll("#choices [aria-pressed=true]")].map(el=>el.id).join();
    expected(!get("air") && picked()==="film", "duplicate or inconsistent Air controls");
    expected(!get("audition").open && !get("demo").getClientRects().length, "demo open on load");
    get("demoTitle").click();
    await request();
    expected(!changes.length && get("demo").getClientRects().length, "poll closed demo or started playback");
    expected(get("version").textContent===mockSample.control_version, "incorrect dashboard version");
    for (const id of ["demo","demo","limited"]) {
      get(id).click();
      await applied();
      expected(changes.pop()===(id==="demo"?"/api/demo-play":"/api/demo-limited"), "demo must restart");
    }
    get("demoTitle").click();
    expected(!get("audition").open, "demo did not collapse");
    reply={...mockSample,air_on:false,air_choices:offChoices,adaptive:false,film:false,profile:"eq"};
    get("film").click();
    await applied();
    expected(changes.pop()==="/api/air-off" && !picked() && get("eq").checked, "deselect changed EQ");
    reply={...mockSample,air_choices:plusChoices,film:false};
    get("adaptive").click();
    await applied();
    expected(changes.pop()==="/api/air-plus" && picked()==="adaptive", "one-click Air+ failed");
    reply=mockSample;
    get("film").click();
    await applied();
    expected(changes.pop()==="/api/air-film" && !changes.length && picked()==="film", "switch must be atomic");
    expected(!get("audition").open, "mode switch opened demo");
    expected(!get("guard").hidden && !get("latencyNote").hidden, "live warnings missing");
    expected(get("delay").textContent === "90.33 ms", "incorrect Film latency");
    expected(!get("pcm").hidden && get("pcmText").textContent.includes("S16LE"), "missing PCM");
    expected(!get("tuning").hidden && get("tuning").textContent.includes("without reconnecting"),"live tuning missing");
    expected(get("addition").hidden, "spurious signal on hold");
    const curve=id=>get(id).getAttribute("d");
    expected(curve("area") && curve("path") && !curve("preview"), "applied curve missing");
    const bass = get("bands").querySelector("input");
    const original=bass.value;
    bass.value="2";
    bass.dispatchEvent(new Event("input"));
    expected(curve("preview") && !get("apply").disabled, "missing slider draft");
    bass.value=original;
    bass.dispatchEvent(new Event("input"));
    expected(!curve("preview") && get("apply").disabled && !get("eqStatus").textContent.includes("Draft"), "phantom draft");
    reply={...mockSample,sink:{...mockSample.sink,filter_rate_hz:22050},playback:{...mockSample.playback,eq:true,chain:"EQ"}};
    await request();
    expected(get("caption").textContent.includes("EQ active") && !curve("path"), "low rate mislabeled as EQ bypass");
    reply={...mockSample,playback:{...mockSample.playback,eq:false,chain:"Direct",live:true}};
    await request();
    expected(!curve("path") && !curve("area") && curve("preview") && get("caption").textContent.includes("bypassed"), "bypass displayed as active");
    reply={...mockSample,codec:"AAC",playback:{...mockSample.playback,transport:"Bluetooth · AAC"}};
    await request();
    expected(get("hint").textContent==="Bluetooth · AAC · "+mockSample.playback.reason, "missing or doubled codec");
    reply=mockSample;
    await request();
    expected(!get("hint").textContent.includes("Bluetooth"),"stale codec after returning to wired audio");
    reply={...mockSample,playback:{...mockSample.playback,verified:true,addition:"Added signal 27 dB below input RMS"},sink:{...mockSample.sink,air_status:{activity_percent:60}}};
    await request();
    expected(!get("addition").hidden && get("addition").textContent.includes("27 dB below"),"missing added signal");
    get("pcm").open=true;
    get("presets").firstChild.click();
    expected(get("eqStatus").textContent.includes("Draft"), "EQ draft missing");
    expected(curve("path") && curve("preview") && curve("path")!==curve("preview"), "draft replaced applied curve");

    offline = true;
    await request();
    for (const id of ["guard", "latencyNote", "pcm", "activity", "others","tuning","addition"]) {
      expected(get(id).hidden, "stale reading in "+id);
    }
    expected(!get("pcmText").textContent && !get("pcm").open, "stale format");
    expected(!curve("area") && !curve("path") && !curve("preview"),"stale EQ curves");
    expected(get("volume").value === "0" && get("level").textContent === "—", "stale volume");
    expected(!document.querySelector("button:enabled, input:enabled"), "enabled while offline");

    offline = false;
    reply = mockSample;
    await request();
    expected(get("addition").hidden && !get("addition").textContent,"stale signal after reconnect");
    expected(!get("guard").hidden && get("notice").hidden, "failed reconnect");
    expected(get("volume").value === "68" && !get("volume").disabled, "volume not restored");
    expected(!get("eqStatus").textContent.includes("Draft"), "old EQ draft returned");
    expected(curve("path") && !curve("preview"),"wrong curve after recovery");

    // A device volume change should not throw away work on the same EQ.
    get("presets").firstChild.click();
    get("mute").click();
    await applied();
    expected(changes.pop() === "/api/mute/42.107", "incorrect output");
    expected(get("eqStatus").textContent.includes("Draft"), "mute lost the EQ draft");
    reply={...mockSample,eq_readable:false,eq_detail:"EQ reading unavailable",can_retry:true,saved_eq:"1,0,0,0,0"};
    await request();
    expected(get("tuning").hidden,"unreadable control still claims live changes");
    expected(get("caption").textContent.includes("preview")&&!get("retry").hidden,"unverified curve claimed");
    reply=mockSample;
    await request();

    // Reuse the same small node ID with a new serial mid-gesture.
    get("mute").dispatchEvent(new PointerEvent("pointerdown"));
    reply={...mockSample,output_ref:"42.851"};
    await request();
    get("mute").click();
    await applied();
    expected(changes.pop() === "/api/mute/42.107", "mute followed the new device");
    get("volume").dispatchEvent(new PointerEvent("pointerdown"));
    reply=mockSample;
    await request();
    get("volume").value = 22;
    get("volume").dispatchEvent(new Event("change"));
    await applied();
    const slider=changes.pop();
    expected(slider === "/api/volume/22/42.851", "slider gesture sent "+slider);

    // A slow poll must not supersede a newer control response.
    const normal = window.fetch;
    window.fetch=async()=>new Response(JSON.stringify({error:"Session busy"}),{status:400});
    await request("air-off");
    expected(!get("volume").disabled && get("notice").textContent==="Session busy", "action rejection discarded state");
    for (const status of [403,200]) {
      window.fetch=async()=>new Response("{",{status});
      await request("air-off");
      expected(!picked() && get("volume").disabled && !curve("path") && !get("choices").querySelector("button:enabled"), "stale controls after failed write");
      if (status===403) expected(get("notice").textContent.includes("Open a new panel"),"missing session advice");
      window.fetch=normal;
      await request();
      expected(picked()==="film" && !get("volume").disabled,"failed write recovery");
    }
    let deliver;
    window.fetch = () => new Promise(resolve => { deliver=resolve; });
    const late = request();
    window.fetch = normal;
    reply = {...mockSample,name:"Changed test output"};
    await request("eq-on");
    deliver(new Response(JSON.stringify(mockSample)));
    await late;
    expected(get("name").textContent === reply.name, "a late response won");
  }
  window.addEventListener("load", () => {
    check().then(() => window.dump("DASHBOARD pass\n"), e => window.dump("DASHBOARD "+e.message+"\n"));
  });
})();
