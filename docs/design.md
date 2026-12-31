# Playback design

## Independent effects

The live controls select direct routing, `eq`, `air-only` or `eq-air`. Turning both effects off removes the filter. Synthesis runs first at 48 kHz and adds 240 model frames (4,336 for Film) plus any [rate conversion delay](#multirate-air). Fixed EQ adds no buffering. With Air alone the tone stage is skipped. With both on the EQ runs even when the graph clock prevents synthesis. Only a stereo frame exceeding full scale is divided by its largest absolute sample. There is no gain envelope, fixed trim or oversampled peak detector on these paths. Peaks between samples remain possible.

The older named profiles remain available to existing service files and the offline comparison player. The linked peak detector and variable tone correction below apply only to those legacy profiles. [Adaptive Air](adaptive.md) varies the synthesized contribution independently of EQ.

### Live changes to a running EQ

In a [dashboard session](controls.md#audition-a-preset) with EQ already on, the host publishes one [curve word](../src/live_eq.rs) shared by its workers. It encodes a mode and five 12-bit slots at 0.0025 dB resolution. Automatic mode selects each worker's own matched curve or Default. A new worker reads the latest selection, including after hotplug. The controller checks the service arguments and compares the previous word before writing. A failed preference save attempts a compare-and-swap back to that word. An incompatible session or a more precise custom curve still needs a new preview.

Once per block the adapter checks for a changed word. The bandpass filters always run while EQ is engaged, including at zero boost. Interpolating their five linear multipliers together over 20 ms crossfades the two responses at the same sample positions. An interrupted fade starts from the current multipliers. This preserves filter states, Air history and alignment. The displayed curve is the target throughout the fade. See the [signal probe](integration.md#changing-eq-during-playback).

## Routing

Hi-Fi Curve binds only playback nodes. On a sink event, the controller reads media class, device association, channel count and position, virtual status and the current graph's object number. It never uses a hardware serial number, program name, window title or a list of devices. A monitor or microphone source is never opened by the installed software.

A [WirePlumber smart filter](https://pipewire.pages.freedesktop.org/wireplumber/policies/smart_filters.html) is inserted in front of each eligible sink. The capture side of this **playback** filter is a virtual audio sink. Its target is the physical node's ephemeral `object.serial`, so explicit device choices and the default device can both work. The passive return stream is tied to the same object. Devices can disappear and return with different object numbers. A mono or surround device is left alone. No special rule singles out a browser or game.

Each [PipeWire filter-chain](https://docs.pipewire.org/page_module_filter_chain.html) runs as an unprivileged client with a private generated configuration. Applications do not load the DSP code. Neither the server configuration nor WirePlumber scripts are edited. A runtime lock prevents duplicate foreground and service instances. The main loop listens for object changes, signals and child exits. Shutdown reaps children. Each worker also requests a parent-death signal. The worker for a failed output is left off until that output reconnects or the filter session is restarted. Other devices keep their workers. Existing audio may briefly drop during a graph change. A forced kill can leave a configuration file in the session runtime directory until logout.

The filter starts disabled. Once WirePlumber exposes its [filters metadata](https://pipewire.pages.freedesktop.org/wireplumber/policies/smart_filters.html#filters-metadata), the host enables only the virtual sink whose instance tag matches its own client. Without policy the controller withdraws its filters. A session manager must be present to link new streams. During retirement, the host clears the worker's route and gives the policy manager 25 ms to process pending removals before requesting a filter rescan. It verifies the endpoint's target and session tag again before clearing its own override. A further 120 ms allows a browser or game to move to a direct route. The same two timers run on normal shutdown. Both delays apply to control changes only. The system default stays unchanged. Removing a playing sink without this step could pause an HTML media element. A hard kill cannot perform this cleanup.

Each graph change rechecks both sides of the filter. An ambiguous source suppresses synthesis in Classic, Air 2 and Film immediately upon detection. Each renderer needs a negotiated stereo PCM format with a recognized sample type on both the actual player and the output. An advertised layout alone can keep EQ available. A missing sample type or channel count holds synthesis until a new format arrives, even if the sample rate is unchanged. Distinct port pairs must feed and return from the filter. Both links on each leg must connect matching `audio.channel` labels, FL to FL and FR to FR. Port order and local numbers can change. A channel tag may arrive before its parent node. At each registry sync the controller keeps only tags for playback nodes, so a new status reader and the running filter see the same channel pairs. Missing channel labels suspend synthesis and leave EQ available. The pair check runs separately for every confirmed stereo player in a mix. A tap of the return sent to a `Stream/Input/Audio` recording client is allowed. Only its registry ID is retained to distinguish a monitor from a second playback destination. If a confirmed stereo input or return has missing, duplicated or crossed connections for 400 ms, the controller withdraws the affected filter so policy can restore a direct link. The same rule applies to a return sent to another playback sink. The grace period covers separate link negotiations. A one-shot timer runs only while checking or withdrawing a damaged path. A policy that bypasses WirePlumber entirely has no such guarantee. Removing a player also invalidates its meter generation before another client can reuse the same node number.

The controller recognizes [PipeWire playback roles](https://docs.pipewire.org/group__pw__keys.html) and [PulseAudio media roles](https://www.freedesktop.org/software/pulseaudio/doxygen/proplist_8h.html). Communications, notifications, accessibility, test, production and DSP roles stay dry apart from selected EQ. Playback streams marked with a nonempty `node.link-group` or a true `node.virtual` flag [in PipeWire](https://pipewire.pages.freedesktop.org/pipewire/group__pw__keys.html) can hide other sources or effects. All three renderers hold on these indirect paths, even when the playback role is music. Untagged players can qualify with verified stereo links and spectral evidence. A single mono port can carry EQ to two distinct destinations even if the source port is tagged FL or FR. Synthesis still waits for stereo PCM. Bluetooth headset and LE Audio duplex profiles are excluded. An unknown layout alone never requests filter removal.

`status --json` takes a read-only snapshot. Active link counts describe the immediately adjacent nodes. A mixer or another filter counts as one stream, regardless of the number of applications behind it. An unmarked upstream mixer inside an application can still look like one ordinary player. A node without an active negotiated format can have a null rate. Equal source and destination rates do not imply an unchanged waveform. The explicit media paths of a pro-audio client may fall outside session policy.

| Status field | Meaning |
| --- | --- |
| `object_serial` | Ephemeral PipeWire object number used with `id` to detect a reused node. Unrelated to hardware serial numbers. |
| `stream_rates_hz` | Distinct active input rates, including any direct streams |
| `stream_pcm` | One entry per input path with `rate_hz`, `sample_format`, `channels` and `filtered`. Direct paths have `filtered` set to false. These are link destinations, including paths under verification. |
| `sample_format`, `channels` | Current raw PCM sample representation and channel count on the output node, where available. The [SPA audio format enumeration](https://docs.pipewire.org/group__spa__param.html) distinguishes planar storage from interleaved samples. No player identity or microphone format is collected. |
| `bluetooth_codec` | Codec identifier reported on the BlueZ sink, when available. [Bluetooth roles and codecs](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/bluetooth.html) describe the wireless connection. The input file can use a different codec. |
| `rate_hz` | Device node's negotiated PCM format |
| `filter_rate_hz`, `filter_rate_source` | Return or input format where specified. A rate-less adapter uses the scheduling driver's format, marked `driver`. Unknown values stay null. |
| `air_model_rate_hz` | Air analysis rate when the effective mode includes the model. It can differ from both the graph and device rates. This does not indicate whether synthesis fired. |
| `adaptive` | The worker selected the Adaptive renderer, including Film. |
| `film` | The worker selected the optional second network. Check `air_status` for activity. |
| `classic_meter` | A managed Classic worker reports live activity. Earlier workers without this marker never receive an active Classic badge. |
| `filtered_game` | A running playback node with the PipeWire Game role feeds this verified filter. Direct players do not set the flag. This is a timing hint for the controls. |
| `link_fault` | `duplicate` means one source feeds both paths. `feedback` means a loop. `stereo` covers a missing, crossed or conflicting connection. Null means no such fault was observed. |
| `peak_guard_recent` | A live EQ or Air worker scaled at least one overflowing stereo frame in the current block or the previous four seconds of audio. False means no recent hit. Null means no matching reading. |
| `air_status` | Recent detector, route and [relative addition level](adaptive.md#reading-the-live-status) for active Air playback. Null when no report is available. |
| `algorithmic_delay_frames` | Expected buffering from the selected DSP and the estimated graph rate |
| `reported_delay_frames` | Frame component of the filter's SPA process latency. Excludes queueing, device and acoustic delay. |
| `live_eq` | This worker has a shared dashboard curve. A change of renderer, profile or rate preference still requires a new session. |
| `eq_readable` | False means that the current curve could not be verified. Do not infer Default or a match from an absent manual setting in that case. |
| `manual_eq`, `autoeq_weights` | Five normalized gains if an explicit curve or a matched device curve was applied. Both can be empty for the built-in default. |
| `high_preference` | The worker’s requested high-rate option, independent of the negotiated clock. |
| `best_high_rate_hz` | Highest candidate advertised by a qualifying wired node. The server's allowed rates can further restrict this. |
| `profile`, `effective_profile` | Requested profile and estimated active DSP mode using the filter rate or, if unknown, the device rate |

During active listening, look for two return channels, one or more incoming streams and no unexpected direct streams. If a direct player remains, check its selected output and whether it requests exclusive hardware access. A missing filter usually means the program is off, the policy is unavailable or the sink is ineligible. Starting a second controller is refused to prevent stacking.

## Three distinct operations

1. The desktop graph converts between client and hardware sample rates. With `--high-rate`, a wired output that advertises an appropriate raw stereo format gets a [node.rate suggestion](https://docs.pipewire.org/page_man_pipewire-props_7.html). PipeWire applies allowed rates when the graph can change safely. The controller never sets `clock.force-rate` on the desktop. Quanta are requests, too. Latency can change if a different graph schedule is selected.
2. The legacy detector reconstructs fractional samples using a 64-tap Blackman-windowed sinc at quarter and half sample offsets. Symmetry supplies the third phase. A conservative L1 bound skips the computation when it cannot change the gain. At 48 kHz this evaluates a 192 kHz time grid for peak detection only. Audio leaves at the current graph rate. Above 96 kHz it measures sample peaks directly.
3. Air predicts an upper-band envelope and adds newly synthesized content. It cannot recover the exact missing phases of a lossy source. Its network always operates at 48 kHz. An optional conversion path works across several graph rates.

Client resamplers are controlled by their own hosts. The two filter endpoints request quality 8 where conversion applies. Clients can use different settings. For administrators who want the same quality across native and PulseAudio playback, a matching playback-only rule in the existing PipeWire client and pipewire-pulse configurations can be used. For example, the following optional fragment belongs under both `client.conf.d` and `pipewire-pulse.conf.d` in a user's PipeWire config directory.

```text
stream.rules = [
    { matches = [ { media.class = "Stream/Output/Audio" } ]
      actions = { update-props = { resample.quality = 8 } } }
]
```

The project installer does not install global client rules. See [PipeWire properties](https://docs.pipewire.org/page_man_pipewire-props_7.html) for the cost of higher quality and the separate server clock policy.

## Multirate Air

With `air-only` or `eq-air`, `--adaptive`, `--film` or `--high-rate` enables this path. Only `--high-rate` requests a different clock. The graph rate determines the conversion ratio. Both the neural network and the filters use portable CPU operations. No weights or external runtime need to be installed. At 48 kHz the conversion path is skipped.

```text
graph PCM ─┬─ original at graph rate, delayed ───────────────────┐
           └─ band-limited copy at 48 kHz → Air correction → SRC ┴─ sum → optional EQ → guard
```

Only the side path is band limited for model analysis. At 192 kHz, a native 39 kHz tone stays in the original branch. It must not alias into a 9 kHz donor. Classic estimates corrections in 12–20 kHz bands. Adaptive estimates target levels and deficits in 8–20 kHz bands. Neither synthesizes ultrasound. If the gate stays closed the delayed original reaches the EQ unchanged. EQ, the stereo overload guard and other graph stages can still modify samples. A mixed bus gives no reliable codec identity.

The two polyphase windowed-sinc filters use a Kaiser window with beta 10. They share an integer phase clock reduced by the greatest common divisor of the two rates. At graph frame n the conversion clock advances through floor(n × 48000 / graph rate). This avoids long-term drift. The transition spans 20 kHz to the lower Nyquist frequency. At high rates the conversion kernels each add 40 model-frame equivalents. At 44.1 kHz the narrower transition requires twice that span. The total delay is rounded up once and the fractional offset placed in the analysis filter. The analysis pre-roll runs the clock without starting the first neural window early. Tables and buffers are allocated before playback. The synthesis filter stops doing dot products when its last nonzero correction has expired.

| Graph kHz | 44.1 | 48 | 88.2 | 96 | 176.4 | 192 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Delay in graph frames | 368 | 240 | 588 | 640 | 1,176 | 1,280 |
| Added milliseconds | 8.34 | 5.00 | 6.67 | 6.67 | 6.67 | 6.67 |

| Film graph kHz | 44.1 | 48 | 88.2 | 96 | 176.4 | 192 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Delay in graph frames | 4,131 | 4,336 | 8,115 | 8,832 | 16,229 | 17,664 |
| Added milliseconds | 93.67 | 90.33 | 92.01 | 92.00 | 92.00 | 92.00 |

The [Film stage](../src/film.rs) adds a 2,048-frame window and four 512-frame hops at 48 kHz. It applies a shared stereo gain to the first stage's addition in each upper band before conversion to the graph rate. It keeps an independent queue of original samples. A route change drops queued edits and resets analysis without discarding the original. [Graph measurements](integration.md#film-timing) verify the extra delay.

For other rates and for sessions without the option, the normal profile fallback applies. Direct, EQ-only and legacy modes keep their existing timing. The LADSPA latency port advertises graph frames at activation and during processing. These figures exclude queues, conversion outside the filter, Bluetooth and device latency.

### Reproduce

```sh
cargo test --locked --workspace --all-features
cargo build --locked --release --workspace --lib --bins --example session --example bench --features neural
target/release/examples/session --multirate --browser --matrix
target/release/examples/bench --multirate
target/release/examples/session --adaptive --browser --matrix
target/release/examples/session --adaptive --demo
target/release/examples/bench --adaptive
```

The session fixture runs on a private virtual device. It checks simultaneous 48 kHz browser and SDL playback through the 192 kHz filter, channel placement, conversion images, simulated Bluetooth exclusions and the measured lag against a dry tap. A separate synthetic probe verifies both the new upper-band energy and the native 39 kHz pilot at the virtual output. The bench verifies Air activity against an EQ-only warm-up and times about 60 seconds of synthetic signal per rate without real-time pacing. The tests also cover phase alignment on fractional clocks, ultrasonic rejection in the analysis branch, reset and callback allocations. These engineering checks do not establish perceptual improvements.

## Tone and gain

Each fixed-pole, unit-peak bandpass is fed the original stereo signal. Its output is scaled by `10^(dB/20) - 1` and summed with the direct signal. Band centers interact, so the parameters below are individual design weights. The listening page plots the combined transfer function.

| Center | Q | Weight |
| ---: | ---: | ---: |
| 130 Hz | 0.75 | +0.50 dB |
| 350 Hz | 0.90 | −0.75 dB |
| 2,300 Hz | 1.15 | +1.00 dB |
| 5,000 Hz | 1.50 | 0.00 dB |
| 10,000 Hz | 0.85 | +0.50 dB |

A session EQ replaces the five fixed weights. Legacy Balanced and Air still adapt around them. Game uses only the requested weights and defaults to skipping the tone bank entirely. Reference always skips tone. Weights are set when the instance is created, before the audio callback.

Every 20 ms a separate Q 1.4 bank sums left and right **power**. Anti-phase content is retained. The detector normalizes energy within each interval before updating a two-second exponential history. It waits for 15 active intervals, then moves shared coefficients with a roughly one-second time constant. A 0.5 dB dead band and progressively reduced weighting 20–34 dB below the strongest region suppress low-evidence changes. The sum of absolute adaptive weights is capped at 0.070. With unit-peak bandpasses that bounds the additive linear response at a fixed setting. Sustained quiet releases the history and brings adaptive weights back to zero. The fixed tone stays in place even for unfamiliar material.

The reference is a preference derived from the centered median spectrum of seven short examples. The [reference data](../model/preference.csv) document it. This is a description of a recording's balance. Inverting a headphone response would require information about the actual headphone, fit and target.

Balanced, Reference and Air send the signal to the peak guard at unity gain. This removes the old 2 dB margin. Loud or boosted passages can engage the guard more often and reduce dynamics. The guard uses a linked detector with a nominal −1 dBFS ceiling, a moving peak queue, a short gain ramp and a 200 ms release. At 48 kHz the interpolation and ramp require 32 + 24 frames. This is an estimate of intersample peaks, without certification or a guarantee against later clipping. Game defaults to flat unity gain. It divides both channels by the larger absolute sample when either exceeds full scale. This is a zero-lookahead sample guard. Boosting a hot signal can introduce distortion. The historical −5 dB stress-test result describes builds through 0.3. It can still produce intersample overs on extreme signals. Unsupported rates outside 32–768 kHz pass through the DSP.

The independent EQ switch and Air mode selector use the same zero-lookahead sample guard as Game. Managed workers for these controls retain a four-second event flag measured in audio frames. At the end of each block they publish the flag and its availability in bits 32 and 33 of the existing report word (availability first). A stream or profile change clears the counter. The reader requires a matching route revision and linked playback. EQ-only meters carry no Air activity. Neither reading nor displaying the flag changes gain, buffering or the guard itself.

## Audio-thread constraints

The audio callback designs no filters, holds no mutexes and performs no filesystem operations. State is per instance, with constant-sized history, no per-frame heap work and shared stereo controls. The optional model reuses preplanned FFT scratch buffers. Both inverse transforms must succeed before a window contributes to either channel. A failed transform drops the proposed edit. Decaying detector state is flushed before it reaches subnormal values. This does not affect the dry input.

Run `cargo test --locked --features neural --test realtime` to check heap use during processing. On Linux, the test also calls the exported LADSPA callback with real meter and EQ mappings, changes profiles, checks the reported latency and reads back activity and peak data for all three renderers.

PipeWire's [filter graph](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/filter-graph/filter-graph.c) reads the latency control during activation. Waiting for the first audio buffer can leave it at zero. The worker passes the initial profile at construction and the adapter publishes latency on activation when the scalar output is already connected. The [LADSPA lifecycle](https://www.ladspa.org/ladspa_sdk/ladspa.h.txt) also permits early activation. The adapter tolerates missing ports and reads no audio or control input until processing begins. Each run updates the latency control for the actual mode.

The status command compares the nominal algorithm delay to PipeWire's reported frame count. A match is labeled `confirmed`. This describes agreement between metadata and the DSP calculation. It cannot establish whether the player applies lip-sync compensation. The independent timing test also measures actual samples.

The LADSPA numeric ID is a private development ID. Loading uses the explicit library path and the `hifi_curve` label. Reserve an assigned ID before distributing it as a general-purpose plugin in a shared LADSPA directory.
