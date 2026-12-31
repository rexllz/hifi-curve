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

// These are listening preferences. No measured headphone correction is implied.
const presets = {
  "Flat":[0,0,0,0,0], "Warm":[1.5,0.75,0,-0.5,-0.5],
  "Bass boost":[2.5,0.5,0,0,0], "Vocal":[-0.5,-0.5,1.5,0.5,0],
  "Soft treble":[0,0,0,-1.5,-1.25], "V-shape":[2,-0.5,-0.5,0.5,1.5],
  "Open-ear":[1.5,0.5,0,-0.5,0], "Dialogue":[-1,-0.75,2,0.5,-0.5]
};
const centers=[130,350,2300,5000,10000], base=[.5,-.75,1,0,.5];
const tunable = p => ["balanced","air","game"].includes(p);
const defaults = p => ["balanced","air"].includes(p) ? base : presets.Flat;
const weights = s => s.eq ? s.eq.split(",").map(Number) : defaults(s.profile);
let draft = null, reset = false;
function edit(values,restore=false) {
  draft = values.slice(); reset=restore;
  displayEq(state);
  controls();
}
const chips=Object.entries(presets).map(([name,gains])=>{
  const button=document.createElement("button");
  button.textContent=name;
  button.disabled=true;
  button.onclick=()=>edit(gains);
  $("presets").append(button);
  return [button,gains];
});
const bandsUI=centers.map((hz,index)=>{
  const label=document.createElement("label");
  label.className="row";
  label.innerHTML='<span>'+hz+' Hz</span><input type="range" min="-4" max="4" step="0.25" disabled><output></output>';
  const slider=label.querySelector("input");
  slider.oninput=()=>{
    const next=(draft || weights(state)).slice();
    next[index]=Number(slider.value);
    edit(next);
  };
  $("bands").append(label);
  return [slider,label.querySelector("output")];
});
function displayEq(s) {
  const p=s.profile, selected=tunable(p) ? p : "balanced";
  const db=draft||weights(s);
  for(const [button,gains] of chips) button.setAttribute("aria-pressed",db.every((v,i)=>v===gains[i]));
  bandsUI.forEach(([input,output],i)=>{
    input.value=db[i];
    output.textContent=(db[i]>0?"+":"")+Number(db[i]).toFixed(2)+" dB";
  });
  $("eqStatus").textContent=draft?"Preview · not applied":s.eq?"Custom · selected":tunable(p)?"Profile default":"Inactive";
  $("eqNote").textContent=selected==="game"?"Game has no fixed trim. Boosts can cause peak distortion.":"Balanced and Air gently adapt around this curve. Reference stays flat.";
  $("apply").textContent="Apply to "+title(selected);
  chart(db,s.sink?.filter_rate_hz>=44100 ? s.sink.filter_rate_hz : 48000);
}
$("reset").onclick=()=>edit(defaults(tunable(state.profile)?state.profile:"balanced"),true);
$("apply").onclick=()=>{
  const mode=tunable(state.profile)?state.profile:"balanced";
  request(mode+(state.high&&canRate(mode)?"-high":"")+"/"+(reset?"default":draft.join(",")));
};
// Parallel bandpasses. This plot excludes dynamic gain and adaptation.
function chart(db,rate) {
  const bands=centers.map((f,i)=>[f,[.75,.9,1.15,1.5,.85][i],db[i]]);
  const scale=Math.max(2,Math.ceil(1.65*Math.max(...db.map(Math.abs))));
  $("topDb").textContent="+"+scale;
  $("bottomDb").textContent="−"+scale;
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
    for (const [center,q,db] of bands) {
      const a = 2*Math.PI*center/rate;
      const b = Math.sin(a)*Math.sin(w)/(2*q), c = Math.cos(w)-Math.cos(a);
      const g = (10**(db/20)-1)*b/(b*b+c*c);
      re += g*b; im += g*c;
    }
    line += (i?"L":"M")+x(f).toFixed(1)+" "+(71-980/scale*Math.log10(Math.hypot(re,im))).toFixed(2);
  }
  $("path").setAttribute("d",line);
  $("area").setAttribute("d",line+"L848 128H52Z");
  $("caption").textContent = (draft?"Preview at ":"Fixed EQ at ")+khz(rate)+" · excludes adaptation, trim and peak protection";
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
  $("hint").textContent = out?.wireless && !out.eligible ? "Bluetooth route excluded. Check for headset call mode and switch to stereo for music." :
    !out?.eligible ? "Default route unavailable or excluded. Check the system audio panel." :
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
  displayEq(s);
}
function controls() {
  for (const el of document.querySelectorAll("button,input")) el.disabled = writing || !state;
  if (!state) return;
  $("apply").disabled ||= !draft;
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
    if (state && (state.profile!==s.profile || state.eq!==s.eq || (writing && action.includes("/") && !action.startsWith("volume/")))) {
      draft=null; reset=false;
    }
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
