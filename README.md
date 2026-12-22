# groovelint – a linter for your music library

[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)

**English** · [Deutsch](README.de.md)

Define rules for your music library, see which albums break them, fix them after a
preview. Self-hosted, written in Rust, built for speed. The idea comes from
[bliss](https://www.blisshq.com/); groovelint is an independent project and shares no
code with it.

> [!NOTE]
> **Nothing to use yet.** This is the skeleton (milestone M0): tag reading, a generator
> for test libraries and a benchmark. The first usable release is v0.1. Plan:
> [Roadmap (German)](docs/ROADMAP.de.md).

> [!WARNING]
> **Fully "vibe-coded".** All code, tests and this README were written by an AI
> (Claude, Anthropic). **No human has reviewed the code line by line.** Use at your own
> risk, see [LICENSE](LICENSE).

## Development

```sh
cargo test --workspace --release
bench/probe.sh 10000      # raw tag reading speed
bench/bliss.sh 10000      # bliss on the same library, needs Docker
```

Test library with known defects; `manifest.json` in it lists all of them:

```sh
cargo run --release -p groovelint-testlib -- generate /tmp/lib --tracks 1000
```

| Crate | Purpose |
|---|---|
| `groovelint` | the program |
| `groovelint-core` | finding files, reading tags |
| `testlib` | test libraries and read benchmark |

The test files hold three seconds of silence, so they are much smaller than real music.
Speeds measured with them are an upper limit.
