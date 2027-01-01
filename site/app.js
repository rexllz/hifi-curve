"use strict";
(() => {
  const $ = id => document.getElementById(id);
  const all = selector => Array.from(document.querySelectorAll(selector));
  const guide = JSON.parse($("guide-data").textContent);
  const langParam = new URL(location.href).searchParams.get("lang");
  let zh = langParam === "zh" || (!langParam && navigator.language.startsWith("zh"));
  const tr = (en, cn) => zh ? cn : en;
  for (const item of all("[data-zh]")) item.dataset.en = item.textContent;
  for (const item of all("[data-label-zh]")) item.dataset.labelEn = item.getAttribute("aria-label");
  for (const item of all("[data-alt-zh]")) item.dataset.altEn = item.alt;
  let scene = "video", preset = 0, mode = "Air+";
  let audio, gain, current, tail, frame = 0, requestNo = 0, selected = 0;
  const cache = [];
  const playButtons = all("[data-clip]");
  const colors = ["var(--amber)", "var(--mint)", "var(--blue)"];

  function sampleCase() {
    return guide.audio.cases.find(v => v.id === $("condition").value);
  }
  function audioCaption() {
    const example = sampleCase();
    $("inputLabel").textContent = example.id === "cut" ? tr("10 kHz cut","截掉高频") : tr("Decoded","压缩后");
    $("fraction").textContent = example.identical ? tr("A = B · unchanged","A = B · 原样通过") :
      tr("Air+ active ", "Air+ 参与 ") + example.activity.toFixed(1) + "%";
  }
  function drawPlot() {
    audioCaption();
    sampleCase().versions.forEach((index, i) => {
      const plot = guide.audio.plots[index];
      const path = plot.map((v, k) => (k === 0 ? "M" : "L") +
        (35 + 492 * k / (plot.length - 1)).toFixed(2) + " " + (13 - 2 * Math.max(v,-80))).join("");
      $("plot" + i).setAttribute("d", path);
    });
    selectClip(0);
  }
  function selectClip(i) {
    selected = i;
    const plot = $("plot" + i);
    plot.parentNode.append(plot);
    $("fill").setAttribute("d", plot.getAttribute("d") + "L527 173H35Z");
    $("player").style.setProperty("--current", colors[i]);
    playButtons.forEach((b, n) => {
      b.setAttribute("aria-pressed", String(n === i));
      $("plot" + n).classList.toggle("hot", n === i);
    });
  }
  function decoded(i) {
    const index = sampleCase().versions[i];
    if (cache[index]) return cache[index];
    const {pcm, channels, rate, frames} = guide.audio;
    const buf = audio.createBuffer(2, frames, rate);
    channels[index].forEach((part,c) => {
      const raw = atob(pcm[part]);
      if (raw.length !== 2 * frames) throw new Error("Incomplete demo");
      const channel = buf.getChannelData(c);
      for (let j = 0, k = 0; j < frames; j++, k += 2) {
        const bits = raw.charCodeAt(k) | (raw.charCodeAt(k + 1) << 8);
        channel[j] = (bits << 16 >> 16) / 32768;
      }
    });
    cache[index] = buf;
    return buf;
  }
  let tone = null, renderedPreset = null;
  // The desktop DSP supplies a linear, mono impulse for both channels.
  // Render at the desktop rate before the browser converts to the output.
  async function equalized(index) {
    const dry = decoded(2);
    const {kernel} = guide.audio.eq.filters[index];
    if (!kernel) return dry;
    if (renderedPreset?.index === index) return renderedPreset.buffer;
    const Render = window.OfflineAudioContext || window.webkitOfflineAudioContext;
    const ctx = new Render(dry.numberOfChannels, dry.length, dry.sampleRate);
    const pcm = Uint8Array.from(atob(kernel), c => c.charCodeAt(0));
    const data = new DataView(pcm.buffer);
    const ir = ctx.createBuffer(1, data.byteLength / 4, dry.sampleRate);
    const h = ir.getChannelData(0);
    for (let i=0; i<h.length; ++i) h[i] = data.getFloat32(i*4, true);
    const filter = ctx.createConvolver(), source = ctx.createBufferSource();
    filter.normalize = false;
    filter.buffer = ir;
    source.buffer = dry;
    source.connect(filter).connect(ctx.destination);
    source.start(0);
    const buffer = await ctx.startRendering();
    renderedPreset = {index, buffer};
    return buffer;
  }
  function clock(seconds) {
    $("toneProgress").value = tone === null ? 0 : seconds;
    if (tone !== null) seconds = 0;
    $("timer").textContent = "0:0" + Math.min(5, Math.floor(seconds)) + " / 0:05";
    $("progress").value = seconds;
  }
  function statusText() {
    const inTone = tone !== null;
    $("playing").textContent = current ? inTone ? tr("Playing EQ example", "正在试听均衡器") :
      tr("Playing ", "正在播放 ") + "ABC"[selected] : tr("Each click starts at zero", "每次点击都从头播放");
    $("toneStatus").textContent = current && inTone ? tr("Playing ", "正在播放 ") + (tone < 0 ? "A" : "B") :
      tr("Matched loudness", "响度已对齐");
    $("toneDry").setAttribute("aria-pressed", String(!!current && tone === -1));
    $("toneWet").setAttribute("aria-pressed", String(!!current && inTone && tone >= 0));
  }
  function stop() {
    requestNo++;
    if (current) {
      const last = current, fade = tail, now = audio.currentTime;
      current = tail = null;
      last.onended = () => { last.disconnect(); fade.disconnect(); };
      fade.gain.setValueAtTime(fade.gain.value, now);
      fade.gain.linearRampToValueAtTime(0, now + .004);
      last.stop(now + .005);
    }
    cancelAnimationFrame(frame);
    tone = null;
    $("stop").disabled = $("toneStop").disabled = true;
    clock(0);
    statusText();
  }
  async function play(i, preview = null) {
    stop();
    tone = preview;
    if (preview === null) selectClip(i);
    const ticket = requestNo;
    $("stop").disabled = false;
    $("toneStop").disabled = preview === null;
    const message = $(preview === null ? "playing" : "toneStatus");
    message.textContent = tr("Opening audio…","正在连接音频…");
    try {
      if (!audio || audio.state === "closed") {
        const Context = window.AudioContext || window.webkitAudioContext;
        audio = new Context();
        gain = audio.createGain();
        gain.gain.value = Number($("level").value) / 100;
        gain.connect(audio.destination);
      }
      if (audio.state !== "running") {
        let timeout;
        try {
          await Promise.race([
            audio.resume(),
            new Promise((_, reject) => { timeout = setTimeout(reject, 5000); })
          ]);
        } finally {
          clearTimeout(timeout);
        }
      }
      if (ticket !== requestNo) return;
      const buffer = preview !== null && preview >= 0 ? await equalized(preview) : decoded(i);
      if (ticket !== requestNo) return;
      const source = audio.createBufferSource();
      source.buffer = buffer;
      const envelope = audio.createGain();
      if (preview !== null) envelope.gain.value =
        preview < 0 ? guide.audio.eq.gain : guide.audio.eq.filters[preview].gain;
      source.connect(envelope);
      envelope.connect(gain);
      source.onended = () => {
        if (current !== source) return;
        current = tail = null;
        source.disconnect();
        envelope.disconnect();
        cancelAnimationFrame(frame);
        $("stop").disabled = $("toneStop").disabled = true;
        clock(5);
        tone = null;
        statusText();
      };
      const start = audio.currentTime;
      source.start(0, 0);
      current = source;
      tail = envelope;
      statusText();
      const tick = () => {
        if (current !== source) return;
        clock(Math.max(0, audio.currentTime - start));
        frame = requestAnimationFrame(tick);
      };
      tick();
    } catch {
      if (ticket !== requestNo) return;
      stop();
      if (audio && audio.state !== "running") {
        audio.close().catch(() => {});
        audio = gain = null;
      }
      message.textContent = tr("Playback failed. Check browser audio.", "未能播放，请检查浏览器声音权限。");
    }
  }
  function setupAudio() {
    drawPlot();
    $("condition").onchange = () => { stop(); drawPlot(); };
    playButtons.forEach((button, i) => { button.onclick = () => play(i); });
    $("stop").onclick = $("toneStop").onclick = stop;
    $("toneDry").onclick = () => play(2, -1);
    $("toneWet").onclick = () => play(2, preset);
    $("level").oninput = $("toneLevel").oninput = e => {
      for (const id of ["level", "toneLevel"]) {
        $(id).value = e.target.value;
        document.querySelector('output[for="' + id + '"]').textContent = e.target.value + "%";
      }
      if (gain) gain.gain.setTargetAtTime(Number(e.target.value) / 100, audio.currentTime, .012);
    };
    window.addEventListener("pagehide", stop);
    document.addEventListener("keydown", e => {
      if (e.key === "Escape" && !$("zoom").open) stop();
    });
  }

  // The build supplies the desktop decision for each scenario and switch combination.
  const scenes = {
    video: ["Web video","网页视频"],
    game: ["Stereo game","双声道游戏"],
    music: ["Music · 44.1k","音乐 · 44.1k"],
    dac: ["USB DAC","USB 耳放"],
    wireless: ["Bluetooth","蓝牙音乐"],
    mixed: ["Two players","同时播放"],
    speech: ["Voice chat","语音通话"],
    relay: ["Virtual mixer","虚拟混音器"],
    unknown: ["Unknown input","输入不明"],
    call: ["Call mode","蓝牙通话模式"],
    surround: ["Surround","环绕声输出"],
    odd: ["64 kHz clock","64 kHz 时钟"],
    peak: ["Strong EQ boost","大幅提升 EQ"],
    idle: ["Paused","暂停播放"]
  };
  const reasons = {
    film: ["Film is active", "Film 正在补高频",
      "A second model uses the next few frames to refine the added treble. It can reduce it, leave it out or add a little more.",
      "第二个模型会多听后面一小段，再决定哪些高频需要少补、不补，或者多补一点。"],
    direct: ["Direct playback", "系统直连",
      "EQ and treble enhancement are off. The session filters are removed. The operating system can still mix or resample audio.",
      "EQ 和高频增强已关闭，移除本次会话的滤镜。操作系统仍可能进行混音或重采样。"],
    eq: ["Only EQ is on", "只调音色",
      "The equalizer changes the tone without adding a playback buffer.",
      "五段均衡器正在工作，没有额外的高频合成或缓冲。"],
    extending: ["{mode} is active", "{mode} 正在补高频",
      "This example has one stereo stream with a clear cutoff. {mode} estimates a small addition from the remaining frequencies.",
      "示例中只有一路双声道声音，高频有明显截断。{mode} 用还在的频段估计合适的补充量。"],
    "no-gap": ["No obvious cutoff", "没有发现明显的高频截断",
      "{mode} keeps the original signal aligned and adds nothing. An enabled EQ still works. This can also happen on high-quality music.",
      "{mode} 保持原声对齐，暂时不添加内容。已打开的 EQ 仍会工作。高品质音乐也常遇到这种情况。"],
    uncertain: ["Keep a quiet passage intact", "不确定时保留原声",
      "Some music naturally has little treble. In this example the cutoff is uncertain. {mode} waits, and the session keeps the existing 44.1 kHz clock.",
      "有些音乐本来就没有多少高频。此例中截频证据不足，{mode} 保持等待，系统继续使用 44.1 kHz。"],
    mixed: ["{mode} waits for a single stream", "等到只剩一路声音",
      "Music and a game overlap. The model avoids treating the combined spectrum as one recording. It checks again when one stops.",
      "音乐和游戏同时出声，混合频谱容易误判。{mode} 暂停补高频，等其中一路结束后重新判断。"],
    communication: ["Let speech pass", "给通话让路",
      "Communication or notification tags put {mode} on hold. EQ can continue on this stereo output. The microphone is untouched.",
      "音频被标记为通话或提示音，{mode} 暂停。双声道输出上的 EQ 可以继续。麦克风不参与处理。"],
    indirect: ["A mixer may have combined sources", "经过了其他混音器",
      "One connection can carry several apps or an earlier effect. When a player identifies itself as virtual or linked, {mode} leaves the signal alone.",
      "混音器的一路声音可能已经叠加了多个应用或经过其他音效。播放端标记为虚拟设备或关联节点时，{mode} 暂停补高频。"],
    "route-unknown": ["Wait for a verified route", "等待确认输入格式",
      "If the input rate or stereo layout is unclear, {mode} stays quiet. A valid stereo output can keep its selected EQ.",
      "输入采样率或声道信息不明确时，{mode} 不补高频。只要输出双声道正常，仍可保留选中的 EQ。"],
    call: ["Headset call mode", "耳机进入蓝牙通话模式",
      "Both effects bypass this output. The Bluetooth call profile limits bandwidth. Check whether you can return to stereo playback after the call.",
      "这种输出直接播放，两个效果都不接入。通话协议本身限制了带宽，通话结束后可检查设备有没有切回双声道。"],
    excluded: ["Keep surround sound intact", "环绕声交给系统",
      "No stereo filter is attached to this multichannel output. A game already mixed to stereo can use the normal route.",
      "多声道输出不会接入这套双声道滤镜。如果游戏本来就混成双声道，可以走常规路径。"],
    unsupported: ["Unsupported processing clock", "当前处理频率不支持 Air",
      "{mode} skips synthesis at this clock. With EQ off, the filter passes the samples along. No extra Air buffer is used.",
      "此时 {mode} 不工作，EQ 仍可独立使用。若 EQ 也关闭，滤镜传递原样本，不增加 Air 的缓冲。"],
    idle: ["Nothing is playing", "正在等待播放",
      "Selected settings stay visible. The app waits for playback before reporting an input, an output rate or any added treble.",
      "可以看到已经选择的设置。只有播放开始后，才能确认输入、输出采样率和当前生效的模式。"]
  };
  function drawRoute() {
    const eq = $("toggleEQ").checked, air = mode !== "off";
    const high = $("toggleHigh");
    if (!eq && !air) high.checked = false;
    high.disabled = !eq && !air;
    const idx = Number(eq) + 2 * Number(high.checked);
    const path = guide.routes[scene][mode][idx];
    for (const button of all(".routeModes button")) {
      button.setAttribute("aria-pressed", String(button.dataset.mode === mode));
    }
    all("#scenes button").forEach(b => b.setAttribute("aria-pressed", String(b.dataset.scene === scene)));
    $("badge").textContent = path.badge;
    $("badge").classList.toggle("warning", path.peak);
    $("sourceRate").textContent = path.input || "—";
    $("chain").textContent = path.chain;
    $("outRate").textContent = path.out || "—";
    $("latency").textContent = path.delay == null ?
      tr("No active filter", "无活跃滤镜") :
      tr("DSP delay ", "处理延时 ") + Number(path.delay.toFixed(2)) + " ms";
    $("ceiling").textContent = path.ceiling ?
      tr("Treble ceiling ", "合成上限 ") + path.ceiling + " kHz" : "";
    const [title, titleZh, why, whyZh] = reasons[mode === "Film" && path.state === "extending" ? "film" : path.state];
    $("decision").querySelector("h3").textContent = tr(title,titleZh).replaceAll("{mode}", mode);
    $("decision").querySelector("p").textContent = tr(why,whyZh).replaceAll("{mode}", mode);
    let note = "";
    if (eq || air) {
      if (scene === "dac") note = tr(
        "Toggle High rates above. This example DAC accepts 192 kHz. The input stays at 48 kHz.",
        "试试切换上方的高采样率开关。此例假设耳放和系统接受 192 kHz 请求。应用仍然送来 48 kHz。");
      else if (scene === "wireless" && air) note = tr(
        "The wireless setting limits synthesis to 18 kHz and reduces its strength. High rates applies to wired devices.",
        "无线策略把合成上限设在 18 kHz 并减小补充量。高采样率偏好仅用于有线设备。");
      else if (["game","video"].includes(scene)) note = tr(
        "This output stays at 48 kHz. Try the USB DAC example to see a high-rate request that succeeds.",
        "此例的输出保持在 48 kHz。切到 USB 耳放示例，可以看到请求高采样率成功时的变化。");
      else if (["mixed","speech","relay","unknown"].includes(scene) && air) note =
        eq ? tr("EQ remains on.", "EQ 继续工作。") :
          tr("Dry keeps the alignment delay. Clear the selected mode to remove it.", "Dry 保留对齐延时。取消已选模式即可移除这段缓冲。");
    }
    if (mode === "Film" && path.delay > 0) note = tr(
      "Film buffers all apps on this path even when treble is unchanged. Switch Film off for less delay.",
      "这条路径上的所有应用都会增加 Film 的缓冲，即使没有补高频。关闭 Film 可降低延时。");
    if (path.latencyNote) note = tr(
      "The player has identified a game. Film still buffers its sound. Choose Air or Air+ for a shorter delay, or clear Film for EQ alone.",
      "播放器把这路声音标为游戏。Film 即使没有补高频，也会让游戏声音延后。选 Air 或 Air+ 可降低延时，再点一次 Film 可去掉这段缓冲。");
    if (path.peak) note = tr(
      "The ! means the boost pushed a stereo frame past the limit. The guard reduced that frame. Try Flat or a smaller boost. Turn EQ off here to compare the badge.",
      "这里的 ! 表示 EQ 提升过多，触发了保护。程序只缩小超限的那一帧。可试试 Flat 或降低增益。关掉这里的 EQ，看看顶栏怎么变。");
    $("decision").querySelector(".explain").textContent = note;
  }

  const presetTips = {
    "Default": ["A gentle starting point. Slightly more presence with a small cut in the low mids.", "温和起步。稍微突出人声和细节，收一点容易发闷的中低频。"],
    "Flat": ["Zero on every band. Choose this to override a headphone match and compare.", "五段全部归零。手动选择 Flat 可以暂时覆盖自动耳机匹配，方便对照。"],
    "Warm": ["Try this if voices sound thin. It lifts bass and softens two upper bands.", "如果人声偏薄，可以试着增加低频厚度，让上方两个频段柔和一点。"],
    "Bass boost": ["Adds weight to the kick drum. Reduce it if the low end starts masking voices.", "让鼓点更厚重。低音盖住人声时可以适当减小。"],
    "Vocal": ["Brings the middle of the voice forward. Useful if lyrics are hard to follow.", "突出人声的清晰度，适合歌词容易被伴奏盖住的情况。"],
    "Soft treble": ["Takes some edge off sharp cymbals and sibilants.", "镲片或齿音太尖锐时，试着柔化高频。"],
    "V-shape": ["Adds weight and sparkle while moving the middle back slightly.", "同时加强低音和高音，中间略收。喜欢鼓点和明亮音色时可以试试。"],
    "Open-ear": ["A small low-frequency lift for a light fit. It cannot correct a poor seal.", "开放式佩戴觉得低频偏少时，可以试试轻微补偿。它无法解决佩戴和密封问题。"],
    "Dialogue": ["Lifts speech cues and reduces rumble. This adjusts the entire mix, including music.", "提高对白存在感，同时减少低频轰鸣。它会调整整段混音，背景音乐也会变化。"]
  };
  function drawCurve() {
    const [name, db] = guide.curves[preset];
    $("toneName").textContent = $("preset").textContent = name;
    $("advice").textContent = tr(...presetTips[name]);
    all("#curves button").forEach((b,i) => b.setAttribute("aria-pressed", String(i === preset)));
    drawBands("bands", db);
  }
  function drawBands(id, db) {
    $(id).setAttribute("aria-label", db.map((v,i) => guide.bands[i] + " Hz " + v + " dB").join(", "));
    all("#" + id + " .band").forEach((band,i) => {
      const value = db[i], bar = band.querySelector("i");
      band.querySelector("b").textContent = (value > 0 ? "+" : "") + value + " dB";
      bar.style.height = (Math.abs(value) * 12.5) + "%";
      bar.style.top = (50 - Math.max(0, value) * 12.5) + "%";
      bar.classList.toggle("down", value < 0);
    });
  }
  let device = 0;
  function drawDevice() {
    const {name, match, weights} = guide.devices[device];
    all("#devices button").forEach((b,i) => b.setAttribute("aria-pressed", String(i === device)));
    $("foundLabel").textContent = match ? tr("Found", "找到了") : tr("No match", "没有找到");
    $("foundName").textContent = match || tr("Default curve", "Default 曲线");
    $("foundText").textContent = match ?
      tr("The device calls itself “" + name + "”. That is enough to find the model.", "设备报的名字是“" + name + "”，凭它就能找到型号。") :
      tr("A DAC does not know which headphones are plugged in. Otofex starts with a mild curve, and you choose the preset.",
        "耳放不知道插着哪副耳机。Otofex 先用温和的默认曲线，预设由你来选。");
    drawBands("deviceBands", weights);
  }
  function drawRates() {
    const path = guide.routes.dac["Air+"][$("rateSwitch").checked ? 3 : 1];
    $("rateIn").textContent = path.input;
    $("rateChain").textContent = path.chain;
    $("rateOut").textContent = path.out;
  }
  function setupExamples() {
    $("rateSwitch").onchange = drawRates;
    guide.devices.forEach(({name}, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = name;
      b.onclick = () => { device = i; drawDevice(); };
      $("devices").append(b);
    });
    for (const id of ["toggleEQ", "toggleHigh"]) $(id).onchange = drawRoute;
    for (const button of all(".routeModes button")) {
      button.onclick = () => {
        mode = mode === button.dataset.mode ? "off" : button.dataset.mode;
        drawRoute();
      };
    }
    for (const name of Object.keys(scenes)) {
      const b = document.createElement("button");
      b.type = "button";
      b.dataset.scene = name;
      b.onclick = () => {scene = name; drawRoute();};
      $("scenes").append(b);
    }
    guide.curves.forEach(([name], i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.textContent = name;
      b.onclick = () => {
        preset = i;
        drawCurve();
        if (tone !== null && tone >= 0) play(2, preset);
      };
      $("curves").append(b);
    });
    for (const id of ["bands", "deviceBands"]) guide.bands.forEach(hz => {
      const section = document.createElement("div");
      section.className = "band";
      section.innerHTML = '<b></b><div class="shade"><i></i></div><span></span>';
      section.querySelector("span").textContent = (hz >= 1000 ? hz / 1000 + " kHz" : hz + " Hz");
      $(id).append(section);
    });
  }
  function language() {
    document.documentElement.lang = zh ? "zh-CN" : "en";
    document.title = tr("Otofex · One EQ for your Linux desktop","Otofex · 一个面板，调好 Linux 桌面的声音");
    $("lang").textContent = tr("中文", "English");
    $("lang").lang = tr("zh-CN","en");
    for (const e of all("[data-zh]")) e.textContent = tr(e.dataset.en,e.dataset.zh);
    for (const e of all("[data-label-zh]")) e.setAttribute("aria-label", tr(e.dataset.labelEn,e.dataset.labelZh));
    for (const e of all("[data-page]")) {
      const link = new URL(e.href);
      link.searchParams.set("lang", zh ? "zh" : "en");
      e.href = link.href;
    }
    for (const e of all("[data-alt-zh]")) e.alt = tr(e.dataset.altEn,e.dataset.altZh);
    if (guide.audio) {
      for (const e of all("#scenes button")) e.textContent = tr(...scenes[e.dataset.scene]);
      audioCaption();
      statusText();
      drawRoute();
      drawCurve();
      drawDevice();
      drawRates();
    }
    $("copyNote").textContent = "";
  }
  function menu(open) {
    $("sections").classList.toggle("open", open);
    $("menu").setAttribute("aria-expanded", String(open));
  }
  $("menu").onclick = () => menu(!$("sections").classList.contains("open"));
  $("sections").onclick = () => menu(false);
  $("lang").onclick = () => {
    zh = !zh;
    language();
    if (location.protocol === "https:" || location.protocol === "http:") {
      const url = new URL(location.href);
      url.searchParams.set("lang", zh ? "zh" : "en");
      history.replaceState(null,"",url);
    }
  };
  $("enlarge").onclick = () => {
    const dialog = $("zoom");
    const expanded = $("screen").cloneNode();
    expanded.removeAttribute("id");
    dialog.querySelector("img")?.remove();
    dialog.append(expanded);
    dialog.showModal();
    dialog.scrollTop = 0;
  };
  $("close").onclick = () => $("zoom").close();
  $("zoom").onclick = event => { if (event.target === $("zoom")) $("zoom").close(); };
  for (const b of all(".copy")) {
    b.onclick = async () => {
      const pre = $(b.dataset.for);
      try {
        await navigator.clipboard.writeText(pre.textContent);
        $("copyNote").textContent = tr("Copied. Review the commands before running them.", "已复制。请先检查命令，再决定是否执行。");
        b.textContent = tr("Copied", "已复制");
      } catch {
        const range = document.createRange();
        range.selectNodeContents(pre);
        const selection = getSelection();
        selection.removeAllRanges();
        selection.addRange(range);
        b.textContent = tr("Selected","已选中");
        $("copyNote").textContent = tr("Use the browser's Copy command.", "请用浏览器的复制功能。");
      }
      setTimeout(() => { b.textContent = tr(b.dataset.en, b.dataset.zh); }, 2300);
    };
  }
  if (guide.audio) {
    setupAudio();
    setupExamples();
  } else {
    for (const item of all(".requires,#player")) item.hidden = true;
    document.querySelector(".fallback").hidden = false;
  }
  language();
})();
