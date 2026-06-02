# envdiff

`.env` と `.env.example` のズレを検出するシンプルな CLI。依存ゼロ。

[![CI](https://github.com/kyo5uke/envdiff/actions/workflows/ci.yml/badge.svg)](https://github.com/kyo5uke/envdiff/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

## 概要

`.env.example` には書いたのに `.env` に設定し忘れていた、あるいは逆に `.env` に
増やしたキーを `.env.example` に書き忘れていた——こういうズレは、新しくクローン
した人がハマったり、本番デプロイで環境変数が抜けて落ちたりする原因になります。

envdiff は「ドキュメントの正本」である `.env.example` と実際の `.env` を比較して、
そのズレを 3 種類に分けて表示します。**値はデフォルトでマスク**するので、ターミナルの
履歴や CI のログにシークレットが残りません。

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

## 特徴

- 依存ゼロ。Rust の標準ライブラリだけで動く単一バイナリ。`npm install` も監査も不要。
- 値はマスク表示（`********`）。どのキーがズレているかだけを出力し、中身は出さない。
- `--ci` でズレがあれば終了コード 1 を返すので、設定漏れを本番ではなく CI で止められる。
- `--fix` で `.env.example` に未記載のキーを書き戻し、ドキュメントが腐らないようにできる。
- Windows / macOS / Linux で動作。

## インストール

```sh
# ソースから（Rust ツールチェインが必要）
cargo install --git https://github.com/kyo5uke/envdiff

# ローカルでビルドする場合
git clone https://github.com/kyo5uke/envdiff
cd envdiff
cargo build --release
# バイナリは target/release/envdiff
```

各 [リリース](https://github.com/kyo5uke/envdiff/releases) に Linux / macOS / Windows
向けのビルド済みバイナリを添付しています。

## 使い方

```text
envdiff [OPTIONS] [EXAMPLE] [ENV]

ARGS:
    EXAMPLE    キーが書かれている参照ファイル   [default: .env.example]
    ENV        実際にチェックする env ファイル   [default: .env]

OPTIONS:
        --example <FILE>   参照ファイルを明示的に指定
        --env <FILE>       env ファイルを明示的に指定
        --ci               ズレ（missing / empty）があれば終了コード 1 で抜ける
        --strict           --ci と併用時、未記載キー（extra）でも失敗扱いにする
        --fix              未記載キーを EXAMPLE に空テンプレとして追記する
        --show-values      値をマスクせずそのまま表示する
        --no-color         色付けを無効化（NO_COLOR も尊重）
    -h, --help             ヘルプを表示
    -V, --version          バージョンを表示
```

### 例

```sh
envdiff                          # .env.example と .env を比較
envdiff --ci                     # ズレがあれば CI を落とす
envdiff --fix                    # 新しいキーを .env.example に書き戻す
envdiff .env.example .env.prod   # 特定の env ファイルをチェック
```

同梱のサンプルで試せます。

```sh
envdiff examples/.env.example examples/.env.local
```

### 終了コード

| コード | 意味                                          |
| ------ | --------------------------------------------- |
| `0`    | ズレなし（または `--ci` なしでズレを検出）    |
| `1`    | `--ci` 付きでズレを検出                       |
| `2`    | 引数または入出力のエラー                      |

## CI 連携

### GitHub Actions

```yaml
- name: Check env drift
  run: |
    cargo install --git https://github.com/kyo5uke/envdiff
    envdiff --ci .env.example .env.ci
```

### pre-commit フック

`.git/hooks/pre-commit` に書いて実行権限を付けておく。

```sh
#!/bin/sh
envdiff --ci || {
  echo "env のズレを検出しました。詳細は 'envdiff' を実行してください"
  exit 1
}
```

## dotenv の解析仕様

- 空行と `#` コメントは無視。
- 先頭の `export ` は許容（`export KEY=value`）。
- 値の前後のシングル / ダブルクオートは外す。
- クオート無しの値では末尾の ` # …` をコメント扱い。クオート内の `#` は保持。
- キーは `[A-Za-z_][A-Za-z0-9_]*` のみ。それ以外の行は読み飛ばす。

## 注意事項

- `.env.example` が無いと比較できないのでエラー（終了コード 2）になります。
- `.env` が無い場合は「全キー未設定」とみなして missing として報告します。
- `--show-values` は値をそのまま出力します。ログに残る場面では使わないでください。

## ライセンス

[MIT](LICENSE)
