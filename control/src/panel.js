"use strict";
const $ = id => document.getElementById(id);
const profiles = [...document.querySelectorAll(".profiles button")];
const key = location.hash.slice(1) || sessionStorage.getItem("session");
if (key) sessionStorage.setItem("session",key);
history.replaceState(null,"","/");
let state, writing = false, dragging = false, sequence = 0;
const title = s => s[0].toUpperCase()+s.slice(1);
const khz = n => n ? (n/1000)+" kHz" : "—";
const canRate = p => ["balanced","reference"].includes(p);

// Parallel fixed bandpasses in Hi-Fi Curve 0.2. This is a diagram, not a live spectrum.
function chart(profile,rate) {
  const flat = ["off","reference"].includes(profile);
  const bands = [[130,.75,.5],[350,.9,-.75],[2300,1.15,1],[5000,1.5,0],[10000,.85,.5]];
  const x = f => 52+796*Math.log10(f/20)/3;
  const marks = [20,100,500,2000,10000,20000];
  $("ticks").replaceChildren();
  for (const f of marks) {
    const label = document.createElementNS("http://www.w3.org/2000/svg","text");
    label.setAttribute("x",x(f)); label.setAttribute("y",147);
    label.setAttribute("text-anchor","middle");
    label.textContent = f>=1000 ? f/1000+"k" : f+"";
    $("ticks").append(label);
  }
  let line = "";
  for (let i=0;i<=360;i++) {
    const f = 20*10**(i/120), w = 2*Math.PI*f/rate;
    let re = 1, im = 0;
    if (!flat) for (const [center,q,db] of bands) {
      const a = 2*Math.PI*center/rate;
      const b = Math.sin(a)*Math.sin(w)/(2*q), c = Math.cos(w)-Math.cos(a);
      const g = (10**(db/20)-1)*b/(b*b+c*c);
      re += g*b; im += g*c;
    }
    line += (i?"L":"M")+x(f).toFixed(1)+" "+(71-980*Math.log10(Math.hypot(re,im))).toFixed(2);
  }
  $("path").setAttribute("d",line);
  $("area").setAttribute("d",line+"L848 128H52Z");
  $("caption").textContent = "Fixed EQ at "+khz(rate)+" · excludes adaptation, trim and peak protection";
}
function draw(s) {
  const out = s.sink, live = out?.running, p = s.profile;
  const routed = live && out.streams_into_filter>0 && out.active_filter_channels===2;
  const actual = out?.effective_profile || out?.profile;
  const hz = out?.filter_rate_hz;
  $("name").textContent = s.name;
  $("live").textContent = live ? (routed ? "Processing" : "Direct playback") : "Idle";
  $("live").classList.toggle("active",live);
  $("input").textContent = live && out.stream_rates_hz.length ? out.stream_rates_hz.map(khz).join(" · ") : "—";
  $("effective").textContent = routed ? title(actual || "unknown") : live ? "Direct" : "—";
  $("output").textContent = live ? khz(out.rate_hz) : "—";
  $("delay").textContent = routed && hz && out.algorithmic_delay_frames!=null ?
    (out.algorithmic_delay_frames*1000/hz).toFixed(2)+" ms" : "—";
  $("off").setAttribute("aria-pressed",p==="off");
  for (const btn of profiles) btn.setAttribute("aria-pressed",p===btn.value);
  $("high").checked = s.high;
  $("rateHelp").textContent = !canRate(p) ? "Available with Balanced and Reference" :
    out?.wireless ? "Bluetooth keeps its negotiated rate" :
    out?.best_high_rate_hz ? "Wired output · request up to "+khz(out.best_high_rate_hz) : "No higher rate advertised on this output";
  $("hint").textContent = !out?.eligible ? "Default route unavailable or excluded. Check the system audio panel." :
    p==="off" ? "Direct playback. Select a profile to enable processing." :
    !live ? title(p)+" selected. Start playback to check the actual rate." :
    !routed ? "No complete filter route on this output." :
    actual!==p ? title(actual||"unknown")+" is active. Air requires a 48 kHz filter clock." :
    out.streams_into_filter+" filtered · "+out.direct_streams+" direct · "+out.active_filter_channels+" return channels";
  if (!dragging) {
    $("volume").value = s.volume ?? 0;
    $("level").textContent = s.volume==null ? "—" : s.volume+"%";
  }
  $("mute").textContent = s.muted ? "Unmute" : "Mute";
  chart(p,hz>=44100 ? hz : 48000);
}
function controls() {
  for (const el of document.querySelectorAll("button,input")) el.disabled = writing || !state;
  if (!state) return;
  $("high").disabled ||= !canRate(state.profile);
  $("volume").disabled ||= state.volume==null;
  $("mute").disabled ||= state.volume==null;
}
async function request(action="status") {
  if (writing) return;
  const seq = ++sequence;
  writing = action!=="status";
  if (writing) controls();
  try {
    const res = await fetch("/api/"+action,{method:"POST",headers:{"X-Session":key||""},signal:AbortSignal.timeout(12000)});
    if (res.status===403) throw Error("Open a new panel from the volume menu.");
    const s = await res.json();
    if (seq!==sequence) return;
    if (!res.ok) throw Error(s.error);
    state = s; draw(s);
    if (writing || $("notice").dataset.network) $("notice").hidden = true;
    delete $("notice").dataset.network;
  } catch (err) {
    if (seq!==sequence) return;
    if (err instanceof TypeError || err.name==="TimeoutError") {
      state = null;
      $("notice").dataset.network = "true";
      for (const id of ["input","output","effective","delay"]) $(id).textContent="—";
      $("hint").textContent="Playback state unavailable.";
      $("live").classList.remove("active");
    }
    $("notice").textContent = state ? err.message : "Disconnected. Open the Web UI again from the volume menu.";
    $("notice").hidden = false;
    $("live").textContent = "Check connection";
  } finally {
    if (seq===sequence) { writing=false; controls(); }
  }
}
for (const btn of profiles) btn.onclick=()=>request(btn.value+(canRate(btn.value)&&state.high?"-high":""));
$("off").onclick=()=>request("off");
$("high").onchange=()=>request(state.profile+($("high").checked?"-high":""));
$("mute").onclick=()=>request("mute");
$("volume").oninput=e=>{ dragging=true; $("level").textContent=e.target.value+"%"; };
$("volume").onchange=e=>{ dragging=false; request("volume/"+e.target.value); };
$("volume").onblur=()=>{dragging=false;};
document.addEventListener("visibilitychange",()=>{if (!document.hidden) request();});
async function poll() {
  if (!document.hidden) await request();
  setTimeout(poll,3000);
}
poll();
