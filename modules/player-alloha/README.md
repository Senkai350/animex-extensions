# Alloha

Reusable player for `alloha.embed.v1`. See the [provider embed contract](https://github.com/Senkai350/animex/blob/master/docs/contracts/provider-embed.md).

Requires AniMex 0.1.1 or later. Resolves the validated episode and dub to
native HLS over HTTPS. The module reads the current player bundle, opens a
provider WebSocket session and supplies the CDN headers through AniMex's
media proxy. Qualities and available WebVTT caption tracks come from the
provider's response. Each resolution reads the current embed configuration,
requests new stream URLs and opens a new playback session at the selected
quality. Failures are reported to the host so it can refresh the episode's
playback candidate or display the failing stage.

Playback credentials are used in memory. The module closes the previous
connection when playback resolves a replacement, and AniMex closes connections
when the module unloads.
