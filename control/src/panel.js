"use strict";
const $ = id => document.getElementById(id);
const key = location.hash.slice(1) || sessionStorage.getItem("session");
if (key) sessionStorage.setItem("session",key);
history.replaceState(null,"","/");
let state, writing = false, dragging = false, sequence = 0, muteTarget = null;
const khz = n => n ? (n/1000)+" kHz" : "—";

let chips=[];
let centers=[], base=[], resonance=[], bandsUI=[];
const weights = s => (s.sink?.autoeq_weights || s.saved_eq)?.split(",").map(Number) || base;
let draft = null;
function edit(values) {
  draft = values.slice();
  displayEq(state);
  controls();
}
function initPresets(presets) {
  chips=presets.map(([name,values])=>{
    const button=document.createElement("button");
    button.textContent=name;
    button.onclick=()=>edit(values.split(",").map(Number));
    $("presets").append(button);
    return [button,values.split(",").map(Number)];
  });
}
function initEqualizer(model) {
  centers=model.centers_hz;
  resonance=model.q;
  base=model.default_db;
  bandsUI=centers.map((hz,index)=>{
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
}
function displayEq(s) {
  const db=draft||weights(s);
  for(const [button,gains] of chips) button.setAttribute("aria-pressed",db.every((v,i)=>v===gains[i]));
  bandsUI.forEach(([input,output],i)=>{
    input.value=db[i];
    output.textContent=(db[i]>0?"+":"")+Number(db[i]).toFixed(2)+" dB";
  });
  $("tuning").hidden=!s.playback.eq_note||s.foreground||s.eq_readable===false;
  $("tuning").textContent=$("tuning").hidden?"":s.playback.eq_note;
  $("eqStatus").textContent=draft?"Draft · press Apply":s.eq_detail+(s.eq_on?"":" · EQ off");
  $("apply").textContent=s.eq_on?"Apply EQ":"Enable EQ";
  chart(db,s.sink?.filter_rate_hz>=32000 ? s.sink.filter_rate_hz : 48000, !s.playback.eq || s.eq_readable===false || !!draft || s.legacy);
}
$("reset").onclick=()=>request("eq-on/default");
$("apply").onclick=()=>request(!draft?"eq-on":"eq-on/"+draft.join(","));
function chart(db,rate,preview) {
  const bands=centers.map((f,i)=>[f,resonance[i],db[i]]);
  const scale=Math.max(2,Math.ceil(1.65*Math.max(...db.map(Math.abs))));
  $("topDb").textContent="+"+scale;
  $("bottomDb").textContent="−"+scale;
  const maximum=Math.min(20000,rate/2);
  const decades=Math.log10(maximum/20);
  const x = f => 52+796*Math.log10(f/20)/decades;
  const marks = [20,100,500,2000,10000,maximum];
  $("ticks").replaceChildren();
  for (const f of marks) {
    const label = document.createElementNS("http://www.w3.org/2000/svg","text");
    label.setAttribute("x",x(f)); label.setAttribute("y",147);
    label.setAttribute("text-anchor","middle");
    label.textContent = f>=1000 ? f/1000+"k" : f+"";
    $("ticks").append(label);
  }
  let line = "", peak = 0;
  for (let i=0;i<=360;i++) {
    const f = 20*10**(decades*i/360), w = 2*Math.PI*f/rate;
    let re = 1, im = 0;
    for (const [center,q,db] of bands) {
      const a = 2*Math.PI*center/rate;
      const b = Math.sin(a)*Math.sin(w)/(2*q), c = Math.cos(w)-Math.cos(a);
      const g = (10**(db/20)-1)*b/(b*b+c*c);
      re += g*b; im += g*c;
    }
    const response=20*Math.log10(Math.hypot(re,im));
    peak=Math.max(peak,response);
    line += (i?"L":"M")+x(f).toFixed(1)+" "+(71-49*response/scale).toFixed(2);
  }
  $("eqNote").textContent=peak>.05 ? "Curve peak ≈ +"+peak.toFixed(1)+" dB · Reduce boosts if peaks sound rough." : "No boost in this EQ curve.";
  $("path").setAttribute("d",line);
  $("area").setAttribute("d",line+"L848 128H52Z");
  $("caption").textContent = (preview?"EQ preview at ":"EQ response only at ")+khz(rate);
}
function drawAir(s) {
  const p = s.playback, choose = s.air_on && !s.legacy;
  const report = p.verified && s.sink?.air_status;
  $("classic").hidden = $("adaptive").hidden = $("film").hidden = $("filmNote").hidden = !choose;
  $("filmNote").classList.toggle("active",!!s.film);
  $("auto").hidden = choose;
  $("classic").setAttribute("aria-pressed",!s.adaptive);
  $("adaptive").setAttribute("aria-pressed",s.adaptive && !s.film);
  $("film").setAttribute("aria-pressed",!!s.film);
  const model = s.film?"Air 2 Film":s.preferred_adaptive?"Air 2":"Classic";
  $("airHelp").textContent = model+" · 48 kHz CPU";
  $("activity").hidden = !report;
  $("addition").textContent = p.addition || "";
  $("addition").hidden = !p.addition;
  $("activity").firstChild.style.width = (report?.activity_percent || 0)+"%";
  $("analysis").textContent = p.analysis || (
    !choose ? "Auto setup selects EQ, Air 2 and a wired high-rate preference." :
    p.state === "classic" ? p.reason :
    s.can_retry ? model+" is waiting for the filter. Use Retry session." :
    ["incomplete","timing","unavailable","checking"].includes(p.state) ? model+" selected. Check the playback path." :
    p.linked && p.delay_ms>0 ? model+" on hold. The alignment delay remains." :
    p.linked ? model+" selected. Synthesis unavailable." :
    p.live ? model+" selected. Current output is direct." : model+" selected. Waiting for stereo playback.");
}
function draw(s) {
  const out=s.sink, p=s.playback;
  if (!chips.length) { initPresets(s.presets); initEqualizer(s.eq_model); }
  drawAir(s);
  $("name").textContent=s.name;
  $("retry").hidden=!s.can_retry;
  $("live").textContent=p.label;
  $("live").classList.toggle("active",p.live);
  $("input").textContent=p.live && p.source_rates ? p.source_rates : "—";
  $("pcm").hidden=!p.pcm;
  $("pcmText").textContent=p.pcm || "";
  $("effective").textContent=p.chain;
  $("output").textContent=p.live ? khz(out?.rate_hz) : "—";
  $("delay").textContent=p.delay_ms==null ? "—" :
    (p.delay_confirmed?"":"≈ ")+p.delay_ms.toFixed(2)+" ms";
  $("delay").title=p.delay_confirmed?"Delay reported by the audio server":"Estimated DSP buffering. Device and transport delays are separate.";
  $("legacy").hidden=!s.legacy;
  $("eq").checked=s.eq_on;
  $("air").checked=s.air_on;
  $("high").checked=s.high;
  $("rateHelp").textContent=s.legacy || s.profile==="off" ? "Enable EQ or Air first" :
    out?.wireless ? "Wired devices only" : out?.best_high_rate_hz ? "Wired · up to "+khz(out.best_high_rate_hz) : "No higher rate advertised";
  $("hint").textContent=[s.codec,p.reason].filter(Boolean).join(" · ");
  for (const [id,text] of [["guard",p.peak_warning],["latencyNote",p.latency_note]]) {
    if ($(id).textContent!==(text||"")) $(id).textContent=text||"";
    $(id).hidden=!text;
  }
  const notes=[];
  if (s.foreground) notes.push("Foreground session · Stop it in the terminal to edit effects here.");
  if (p.linked) {
    notes.push([p.filter_rate && "Filter "+p.filter_rate,
      p.input_streams+" filtered",p.direct_streams+" direct"].filter(Boolean).join(" · "));
  }
  for (const other of s.other_outputs) notes.push(other.line);
  $("others").textContent=notes.join("\n");
  $("others").hidden=!notes.length;
  $("listening").textContent=s.demo?"Playing · click to restart":"Each play starts at 0:00";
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
  $("apply").disabled ||= !draft && state.eq_on;
  $("high").disabled ||= state.legacy || state.profile==="off";
  $("stop").disabled ||= !state.demo;
  $("off").disabled ||= state.profile==="off";
  $("high").title=state.high?"The graph can decline this request.":"Request the highest supported wired rate up to 192 kHz.";
  $("volume").disabled ||= state.volume==null || !state.output_ref;
  $("mute").disabled ||= state.volume==null || !state.output_ref;
  $("retry").disabled ||= !state.can_retry;
  if (state.foreground) {
    for (const el of document.querySelectorAll(".profiles input,#airMode button,#legacy,#eqPanel button,#eqPanel input,#off")) el.disabled=true;
  }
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
    if (state && (s.foreground!==state.foreground || state.output_ref!==s.output_ref || state.saved_eq!==s.saved_eq || (writing && action.includes("/") && !action.startsWith("volume/") && !action.startsWith("mute/")))) {
      draft=null;
    }
    state = s; draw(s);
    if (writing || $("notice").dataset.network) $("notice").hidden = true;
    delete $("notice").dataset.network;
  } catch (err) {
    if (seq!==sequence) return;
    if (!writing || err instanceof TypeError || err.name==="TimeoutError") {
      state = null; draft=null; dragging=false; muteTarget=null;
      $("retry").hidden=true;
      $("eqStatus").textContent="No current settings";
      $("eqNote").textContent="";
      $("level").textContent="—";
      $("volume").value=0;
      $("high").title="";
      $("pcm").hidden=true;
      $("pcm").open=false;
      $("pcmText").textContent="";
      $("listening").textContent="Demo state unknown";
      $("notice").dataset.network = "true";
      for (const id of ["input","output","effective","delay"]) $(id).textContent="—";
      $("hint").textContent="Playback state unavailable.";
      $("analysis").textContent="No live reading";
      $("activity").hidden=true;
      for(const id of ["classic","adaptive","film","filmNote","auto"]) $(id).hidden=true;
      $("airHelp").textContent="No current settings";
      $("rateHelp").textContent="No current settings";
      $("mute").textContent="Mute";
      $("legacy").hidden=true;
      $("delay").title="";
      for (const id of ["others","guard","latencyNote","tuning","addition"]) {
        $(id).textContent="";
        $(id).hidden=true;
      }
      $("name").textContent="No current reading";
      $("caption").textContent="Last EQ preview";
      for(const id of ["eq","air","high"]) $(id).checked=false;
      $("live").classList.remove("active");
    }
    if (state) draw(state);
    $("notice").textContent = state ? err.message : "Disconnected. Open the Web UI again from the volume menu.";
    $("notice").hidden = false;
    if(!state) $("live").textContent="Disconnected";
  } finally {
    if (seq===sequence) { writing=false; controls(); }
  }
}
for(const id of ["eq","air","high"]) {
  $(id).onchange=()=>request(id+($(id).checked?"-on":"-off"));
}
$("demo").onclick=()=>request("demo-play");
$("limited").onclick=()=>request("demo-limited");
$("stop").onclick=()=>request("demo-stop");
$("auto").onclick=()=>request("auto");
$("adaptive").onclick=()=>request("adaptive-on");
$("film").onclick=()=>request("film-on");
$("classic").onclick=()=>request("adaptive-off");
$("legacy").onclick=$("off").onclick=()=>request("off");
$("retry").onclick=()=>request("retry");
// A device can change between press and release. Use the reference from
// the start of a gesture and ask Rust to check it against the live sink.
$("mute").onpointerdown=()=>{muteTarget=state?.output_ref};
$("mute").onpointercancel=()=>{muteTarget=null};
$("mute").onkeydown=e=>{
  if (!e.repeat && (e.key===" " || e.key==="Enter")) muteTarget=state?.output_ref;
};
$("mute").onclick=()=>{
  const seen=muteTarget||state?.output_ref;
  muteTarget=null;
  if (seen) request("mute/"+seen);
};
$("volume").onpointerdown=()=>{dragging=state?.output_ref||false};
$("volume").oninput=e=>{dragging ||= state?.output_ref; $("level").textContent=e.target.value+"%";};
$("volume").onchange=e=>{
  const seen=dragging||state?.output_ref;
  dragging=false;
  if(seen)request("volume/"+e.target.value+"/"+seen);
};
$("volume").onpointercancel=()=>{dragging=false};
$("volume").onpointerup=()=>{setTimeout(()=>{dragging=false},0)};
$("volume").onblur=()=>{dragging=false;};
document.addEventListener("visibilitychange",()=>{if (!document.hidden) request();});
async function poll() {
  if (!document.hidden) await request();
  setTimeout(poll,2000);
}
poll();
