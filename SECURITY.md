# Security and privacy

Hi-Fi Curve is an experimental per-user audio client. It runs with the permissions of your desktop account. Build from reviewed source, keep the executable and library in user-controlled locations, and use a trusted tool search path. No administrative privileges are required. The playback process connects to local PipeWire sockets. It does not save samples, download models, open a microphone or send analytics.

The offline page decodes local audio in the browser. Use an updated browser and trusted files. The separate data preparation example contacts the pinned public archive only when asked to download. It checks each recording against its manifest before invoking a local decoder. Keep build dependencies and media decoders updated.

If playback behaves unexpectedly, lower the listening level and exit the foreground command or run `hifi-curve off` for the installed service. To report a sensitive issue, contact the distributor or maintainer privately using a verified contact channel for the copy you received. This source snapshot does not designate a public reporting address. Include the release version, minimal synthetic reproduction, expected behavior and impact. Omit credentials, account details, device identifiers and personal audio. Avoid posting private diagnostic dumps in a public issue.
