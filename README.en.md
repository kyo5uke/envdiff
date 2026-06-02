# envdiff

English | [日本語](README.md)

A tiny CLI that finds key drift between your `.env` and `.env.example`.

[![CI](https://github.com/kyo5uke/envdiff/actions/workflows/ci.yml/badge.svg)](https://github.com/kyo5uke/envdiff/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

```text
envdiff .env.example ↔ .env

  Missing in .env (defined in .env.example but absent from .env):
    - REDIS_URL
    - PORT

  Empty values in .env:
    ∅ API_KEY

  Undocumented in .env.example (present in .env):
    + DEBUG_SECRET = ********

  Summary: 2 missing, 1 empty, 1 undocumented
```

It surfaces keys you added to `.env.example` but forgot to set in `.env`, the
other way around, and keys left empty. Values are masked, so secrets never end
up in your terminal or CI logs.

## Install

```sh
cargo install --git https://github.com/kyo5uke/envdiff
```

Prebuilt binaries for Linux / macOS / Windows are on the [Releases](https://github.com/kyo5uke/envdiff/releases) page.

## Usage

```sh
envdiff                          # compare .env.example against .env
envdiff --ci                     # exit 1 on drift (for CI)
envdiff --fix                    # write undocumented keys back to .env.example
envdiff .env.example .env.prod   # compare specific files
```

| Option | Description |
| --- | --- |
| `--example <FILE>` | Set the reference file explicitly (default `.env.example`) |
| `--env <FILE>` | Set the env file to check explicitly (default `.env`) |
| `--ci` | Exit 1 if there is drift (missing / empty keys) |
| `--strict` | With `--ci`, also fail on undocumented keys |
| `--fix` | Append undocumented keys to `.env.example` as blank templates |
| `--show-values` | Print real values instead of masking them |
| `--no-color` | Disable colored output (also respects `NO_COLOR`) |

Exit codes: `0` (in sync) / `1` (drift with `--ci`) / `2` (error).

## License

[MIT](LICENSE)
