# Contributing

**English** · [Deutsch](CONTRIBUTING.de.md)

Thank you for helping. You need not be a programmer for that.

## Without programming

- **Something is wrong:** [open an issue](https://github.com/gbomacfly/groovelint/issues/new/choose). Version, installation
  and the lines from the log help most. Please never attach music that you may not share.
- **Security problems** go [here in private](SECURITY.md), not into an issue.
- **Questions and ideas:** [Discussions](https://github.com/gbomacfly/groovelint/discussions). The
  [roadmap](docs/ROADMAP.md) and the [milestones](https://github.com/gbomacfly/groovelint/milestones) say what is planned.
- **Your language is missing:** a text file is all it takes, see [Translating](docs/TRANSLATING.md).

## With programming

Talk about larger changes in an issue first, so that nobody works for nothing.

You need a current stable [Rust](https://rustup.rs). There are no other dependencies.

```sh
cargo run --release -p groovelint-testlib -- generate /tmp/lib --tracks 1000   # music for trying out
cargo run --release -p groovelint -- --db /tmp/g.db serve /tmp/lib
```

Before a pull request:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --release --locked
```

What matters here, in this order:

1. **No file may ever be damaged.** Whatever changes files goes through a preview and the journal and can be undone. The new
   file is built next to the old one and compared with it. There are tests for this, new kinds of changes need their own.
2. **Nothing goes to the internet** unless somebody has switched it on.
3. **People need not search.** New pages get a chapter in the [guide](docs/GUIDE.md), in English and, if you can, in German. They
   work on a phone, on a wide monitor, with the keyboard and with a screen reader.
4. **Fast.** `bench/scan.sh 50000` should not get slower.

Texts in the web UI go through `t!("…")`. After adding some, run
`GROOVELINT_UPDATE_TEXTS=1 cargo test -p groovelint --test texts` and fill in the new lines in `locales/de.toml`, or say
that you do not speak German.

The documents are there in English and German, `X.md` and `X.de.md`. If you change one, change the other as well, or say that it is
still missing.

The code was written by an AI (Claude, Anthropic), and AI is welcome for contributions, too. You are responsible for what you send:
read it, try it out, and say so in the pull request.

## Releases

A tag `vX.Y.Z` on a commit that has passed the CI publishes everything, once the tests have passed again: programs, `.deb` and images, then
crates.io, the package source for apt and the app for Home Assistant, and with the macOS programs the Homebrew tap. Each of these secrets switches on one place, without it that place is left out:

| Secret | For |
|---|---|
| `DOCKERHUB_USERNAME`, `DOCKERHUB_TOKEN` | Docker Hub, an access token that may read, write and delete; the last is needed for the description there |
| `TAP_KEY` | the private half of a deploy key of `homebrew-tap` |
| `APT_KEY` | the private half of a deploy key of [`apt`](https://github.com/gbomacfly/apt), the package source for Debian and Ubuntu |
| `HA_APPS_KEY` | the private half of a deploy key of [`ha-apps`](https://github.com/gbomacfly/ha-apps), the apps for Home Assistant |

crates.io needs no secret: both crates trust the workflow `ci.yml` of this repository (*Settings → Trusted Publishing* there).

By contributing you agree that your work is under the [Apache License 2.0](LICENSE).
Please read the [code of conduct](CODE_OF_CONDUCT.md), too.
