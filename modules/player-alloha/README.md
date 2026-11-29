# Alloha

Reusable player for `alloha.embed.v1`. See the [provider embed contract](https://github.com/Senkai350/animex/blob/master/docs/contracts/provider-embed.md).

Requires AniMex 0.1.1 or later. Resolves the validated episode and dub to
native HLS over HTTPS. The module reads the current player bundle, opens a
provider WebSocket session and supplies the CDN headers through AniMex's
media proxy. Qualities and available WebVTT caption tracks come from the
provider's response. If native playback cannot be prepared, the module returns
the original official iframe for the same episode and dub. In that mode the
provider's player manages the connection, captions and timeline. The host can
request this mode with the per-call `playback.prefer_embed` setting when CDN
access fails after the native link has been resolved.

Playback credentials are used in memory. The module closes the previous
connection when playback resolves a replacement, and AniMex closes connections
when the module unloads.
