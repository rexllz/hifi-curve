# Recording provenance

The manifests identify public recordings in [SoundSafari at 655388f](https://github.com/SoundSafari/CC0-1.0-Music/tree/655388f987eacf6d08d73080fcc3e727f267bfde). Each row gives the split, Freesound ID, SHA-256 of the archived file and path. Resolve an ID at `https://freesound.org/s/ID/`. The preparation tool verifies bytes before decoding. A hash identifies the archived version. It cannot establish rights.

Source-page checks on 2026-12-29 gave the following results.

| File | Purpose | CC0 | Other or unresolved |
| --- | --- | ---: | --- |
| [sources.txt](sources.txt) | 14 training and 3 validation | 17 | None |
| [sources.txt](sources.txt) | 8 initial tests | 7 | 703645 unavailable |
| [unseen.txt](unseen.txt) | 32 older audit recordings | 31 | 688757 unavailable |
| [holdout.txt](holdout.txt) | 32 new evaluation recordings | 28 | 30708 CC BY 4.0, 100877, 338828 and 538251 unavailable |

[Little_Black_Rain_Cloud.wav by UncleSigmund](https://freesound.org/s/30708/) is marked [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) on Freesound. For evaluation we decoded an excerpt to stereo 48 kHz, applied codec, mixing and processing variants and retained numerical scores. All exceptions in the table are evaluation-only. The only bundled excerpt is [minifunk](../control/assets/README.md), a CC0 training track. Check the original terms before reuse.

The checkpoint is trained from scratch. See the [model card](README.md) for training, hashing and the separate tonal preference data. The project MIT license covers the original code and checkpoint.
