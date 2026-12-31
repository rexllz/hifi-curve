# Playback design

## Independent effects

The live controls select direct routing, `eq`, `air-only` or `eq-air`. Both switches off removes the filter. Synthesis runs first at 48 kHz and adds 240 frames. Fixed EQ adds no buffering. With Air alone the tone stage is skipped. With both on the EQ runs even when the graph clock prevents synthesis. Only a stereo frame exceeding full scale is divided by its largest absolute sample. There is no gain envelope, fixed trim or oversampled peak detector on these paths. Peaks between samples remain possible.

The older named profiles remain available to existing service files and the offline comparison player. The linked peak detector and adaptive behavior below apply only to those legacy profiles.

## Routing

Hi-Fi Curve binds only playback nodes. On a sink event, the controller reads media class, device association, channel count and position, virtual status and the current graph's object number. It never uses a hardware serial number, program name, window title or a list of devices. A monitor or microphone source is never opened by the installed software.

A [WirePlumber smart filter](https://pipewire.pages.freedesktop.org/wireplumber/policies/smart_filters.html) is inserted in front of each eligible sink. The capture side of this **playback** filter is a virtual audio sink. Its target is the physical node's ephemeral `object.serial`, so explicit device choices and the default device can both work. The passive return stream is tied to the same object. Devices can disappear and return with different object numbers. A mono or surround device is left alone. No special rule singles out a browser or game.

Each [PipeWire filter-chain](https://docs.pipewire.org/page_module_filter_chain.html) runs as an unprivileged client with a private generated configuration. Applications do not load the DSP code. Neither the server configuration nor WirePlumber scripts are edited. A runtime lock prevents duplicate foreground and service instances. The main loop listens for object changes, signals and child exits. Shutdown reaps children. Each worker also requests a parent-death signal. An unexpected worker exit tears down the remaining filters to make recovery predictable. Normal policy then restores playback. Existing audio may briefly drop during a graph change. A forced kill can leave a configuration file in the session runtime directory until logout.

`status --json` takes a read-only snapshot. Active link counts describe the immediately adjacent nodes. A mixer or another filter counts as one stream, regardless of the number of applications behind it. A node without an active negotiated format can have a null rate. Equal source and destination rates do not imply an unchanged waveform. The explicit media paths of a pro-audio client may fall outside session policy.

| Status field | Meaning |
| --- | --- |
| `stream_rates_hz` | Distinct active input formats, including any direct streams |
| `rate_hz` | Device node's negotiated PCM format |
| `filter_rate_hz`, `filter_rate_source` | Return or input format where specified. A rate-less adapter uses the scheduling driver's format, marked `driver`. Unknown values stay null. |
| `algorithmic_delay_frames` | Expected buffering from the selected DSP and the estimated graph rate |
| `reported_delay_frames` | Frame component of the filter's SPA process latency. Excludes queueing, device and acoustic delay. |
| `best_high_rate_hz` | Highest candidate advertised by a qualifying wired node. The server's allowed rates can further restrict this. |
| `profile`, `effective_profile` | Requested profile and estimated active DSP mode using the filter rate or, if unknown, the device rate |

During active listening, look for two return channels, one or more incoming streams and no unexpected direct streams. If a direct player remains, check its selected output and whether it requests exclusive hardware access. A missing filter usually means the program is off, the policy is unavailable or the sink is ineligible. Starting a second controller is refused to prevent stacking.

## Three distinct operations

1. The desktop graph converts between client and hardware sample rates. With `--high-rate`, a wired output that advertises an appropriate raw stereo format gets a [node.rate suggestion](https://docs.pipewire.org/page_man_pipewire-props_7.html). PipeWire applies allowed rates when the graph can change safely. The controller never sets `clock.force-rate` on the desktop. Quanta are requests, too. Latency can change if a different graph schedule is selected.
2. The legacy detector reconstructs fractional samples using a 64-tap Blackman-windowed sinc at quarter and half sample offsets. Symmetry supplies the third phase. A conservative L1 bound skips the computation when it cannot change the gain. At 48 kHz this evaluates a 192 kHz time grid for peak detection only. Audio leaves at the current graph rate. Above 96 kHz it measures sample peaks directly.
3. Air predicts an upper-band envelope and adds newly synthesized content. It cannot recover the exact missing phases of a lossy source. It has an independent switch and is only active at 48 kHz.

Client resamplers are controlled by their own hosts. The two filter endpoints request quality 8 where conversion applies. Clients can use different settings. For administrators who want the same quality across native and PulseAudio playback, a matching playback-only rule in the existing PipeWire client and pipewire-pulse configurations can be used. For example, the following optional fragment belongs under both `client.conf.d` and `pipewire-pulse.conf.d` in a user's PipeWire config directory.

```text
stream.rules = [
    { matches = [ { media.class = "Stream/Output/Audio" } ]
      actions = { update-props = { resample.quality = 8 } } }
]
```

The project installer does not install global client rules. See [PipeWire properties](https://docs.pipewire.org/page_man_pipewire-props_7.html) for the cost of higher quality and the separate server clock policy.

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

## Audio-thread constraints

The audio callback designs no filters, holds no mutexes and performs no filesystem operations. State is per instance, with constant-sized history, no per-frame heap work and shared stereo controls. The optional model reuses preplanned FFT scratch buffers. A dedicated integration test counts heap operations around the first and subsequent frames and reset.

PipeWire's [filter graph](https://github.com/PipeWire/pipewire/blob/1.6.12/spa/plugins/filter-graph/filter-graph.c) reads the latency control during activation. Waiting for the first audio buffer can leave it at zero. The worker passes the initial profile at construction and the adapter publishes latency on activation when the scalar output is already connected. The [LADSPA lifecycle](https://www.ladspa.org/ladspa_sdk/ladspa.h.txt) also permits early activation. The adapter tolerates missing ports and reads no audio or control input until processing begins. Each run updates the latency control for the actual mode.

The status command compares the nominal algorithm delay to PipeWire's reported frame count. A match is labeled `confirmed`. This describes agreement between metadata and the DSP calculation. It cannot establish whether the player applies lip-sync compensation. The independent timing test also measures actual samples.

The LADSPA numeric ID is a private development ID. Loading uses the explicit library path and the `hifi_curve` label. Reserve an assigned ID before distributing it as a general-purpose plugin in a shared LADSPA directory.
