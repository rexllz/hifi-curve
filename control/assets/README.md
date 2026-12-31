# Listening demo

[minifunk by ADnova](https://freesound.org/s/475302/) is marked [CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). The stereo WAV came from the [pinned SoundSafari archive](https://github.com/SoundSafari/CC0-1.0-Music/blob/655388f987eacf6d08d73080fcc3e727f267bfde/freesound.org/475302__adnova__minifunk.wav). The source SHA-256 matches the entry for 475302 in [sources.txt](../../model/sources.txt). This recording is also in the training partition. Use it to compare settings by ear. It cannot test model generalization.

The embedded excerpt starts 9.23 seconds into the original. It is resampled from 44.1 to 48 kHz with a short fade at each edge. The demo file alone has 6 dB of extra headroom. No recording or downloading occurs during playback.

```sh
ffmpeg -nostdin -ss 9.23077 -i 475302__adnova__minifunk.wav \
  -af 'aresample=48000:resampler=soxr,atrim=end_sample=443077,afade=t=in:d=0.025,afade=t=out:st=9.15:d=0.08,volume=-6dB' \
  -f s16le minifunk.pcm
```

The included 443077-frame stereo PCM file has SHA-256 `f6ebef209c8116270508d93b0f0cedb519320bb965d11347d85105899158ec33`.
