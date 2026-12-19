# mdv — Windows 用の高速 Markdown ビューア

ターミナルから `mdv README.md` と打つと、VS Code の Markdown プレビューのような見た目でファイルを表示するウィンドウが開き、ターミナルはすぐに戻ってきます。
編集は vim / nvim / nano などいつものエディタで行い、保存すると表示が自動で更新されます。

![ブルーテーマの mdv ウィンドウ](docs/screenshot-blue.png)

- **すぐ開く** — ネイティブの小さな実行ファイル (約 3 MB) と Windows 標準の WebView2 だけで動きます。Electron のようにブラウザを抱えていません
- **ターミナルを拘束しない** — `code a.txt` と同じく、ウィンドウを開いたらコマンドは即終了します
- **きれいに表示** — GitHub / VS Code 風のスタイル。ライト・ダーク・ブルー (Tomorrow Night Blue 風)・自動 (Windows の設定に追従) の 4 テーマ
- **ウィンドウサイズに追従** — 幅を変えると常にレイアウトし直されます。広い表はその場で横スクロール
- **ファイルを監視** — 保存するとスクロール位置を保ったまま表示を更新
- **Markdown 内の HTML に対応** — `<details>`、`<kbd>`、`<img width>`、`<br>`、`<sub>` など
- **PDF 出力は別プログラム** — `mdv-pdf` がビューアと同じ見た目で PDF (しおり・ページ番号付き) や単一 HTML を書き出します。ビューア本体には含めていないので軽いままです

![ライトテーマとダークテーマ](docs/screenshot-light-dark.png)

### 速さの目安

GitHub Actions の Windows 環境 (CI) で毎回計測している値です。

| 項目 | 時間 |
|---|---|
| コマンド実行からターミナルが戻るまで | 約 15–25 ms |
| テーマ色のウィンドウが表示されるまで | 約 30–60 ms |
| 内容が表示されるまで | 約 0.3–0.9 秒 (PC 起動後の初回は WebView2 の準備で数秒かかることがあります) |
| ファイル保存から表示更新まで | 約 0.03–0.25 秒 |
| `mdv-pdf` で PDF 1 ファイル | 約 0.5–1.3 秒 |

## 必要なもの

- Windows 10 / 11 (x64 または ARM64)
- Microsoft Edge WebView2 ランタイム — Windows 11 と更新済みの Windows 10 には最初から入っています。無い場合は起動時に案内が出ます ([ダウンロード](https://developer.microsoft.com/microsoft-edge/webview2/))

## インストール

### ビルド済みのファイルを使う

[最新のリリース](https://github.com/shore6/mdv/releases/latest) から zip をダウンロードします (普通の PC は `windows-x64`、Snapdragon などの ARM 版 Windows は `windows-arm64`)。展開して `mdv.exe` と `mdv-pdf.exe` を PATH の通ったフォルダに置きます。
例: PowerShell で `%LOCALAPPDATA%\Programs\mdv` に置いて PATH に追加する場合 (展開したフォルダで実行):

```powershell
$dir = "$env:LOCALAPPDATA\Programs\mdv"
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item .\mdv.exe, .\mdv-pdf.exe $dir
$path = [Environment]::GetEnvironmentVariable('Path', 'User')
if (($path -split ';') -notcontains $dir) { [Environment]::SetEnvironmentVariable('Path', "$path;$dir", 'User') }
```

新しいターミナルを開くと `mdv` が使えます。

> [!NOTE]
> 署名していない実行ファイルなので、ダウンロードした zip から取り出すと SmartScreen の警告が出ることがあります。
> 展開前に zip のプロパティで「許可する」にチェックするか、`Unblock-File .\mdv-*.zip` を実行してください。

### ソースからビルドする

[Rust](https://rustup.rs/) と Visual Studio Build Tools (「C++ によるデスクトップ開発」) が必要です。

```powershell
cargo install --git https://github.com/shore6/mdv mdv mdv-pdf
```

`~\.cargo\bin` に `mdv.exe` と `mdv-pdf.exe` が入ります。手元でビルドする場合は `cargo build --release` で `target\release\` にできます。

## 使い方

```powershell
mdv README.md          # ウィンドウで開く (ターミナルはすぐ戻る)
mdv .                  # フォルダを渡すとその中の README を表示
mdv a.md b.md          # ファイルごとにウィンドウを開く
mdv                    # ファイルを選ぶダイアログを出す
mdv -t dark notes.md   # テーマを指定 (light / dark / blue / auto)
mdv -w notes.md        # 中央寄せをやめてウィンドウ幅いっぱいに表示
mdv --wait notes.md    # ウィンドウを閉じるまでコマンドを終了しない
```

テーマ・全幅表示・ウィンドウの大きさ・拡大率は前回の状態を覚えています。

### ウィンドウでの操作

| キー | 動作 |
|---|---|
| `j` / `k` | 下 / 上にスクロール |
| `d` / `u` | 半ページ下 / 上 |
| `Space` / `Shift+Space` | 1 ページ下 / 上 |
| `g` / `G` | 先頭 / 末尾へ |
| `t` / `Shift+T` | テーマ切り替え (ライト → ダーク → ブルー → 自動) |
| `w` | 全幅 / 中央寄せの切り替え |
| `r` / `F5` | 再読み込み |
| `Ctrl+F` | ページ内検索 |
| `Ctrl+ホイール`、`Ctrl++` / `Ctrl+-` / `Ctrl+0` | 拡大 / 縮小 / 100% |
| `Ctrl+P` | 印刷 (「PDF として保存」も可。常にライトテーマで印刷) |
| `Alt+←` / `Alt+→` | 戻る / 進む |
| `Ctrl+O` | 別のファイルを開く |
| `F11` | 全画面表示 |
| `q`、`Ctrl+W` | 閉じる |
| `?` | ショートカット一覧 |

- 文書内の `.md` へのリンクは同じウィンドウで開きます。`Ctrl` / `Shift` + クリックか中クリックで新しいウィンドウ
- `https://` のリンクは既定のブラウザで、画像や PDF などのローカルファイルは関連付けられたアプリで開きます (`.exe` や `.bat` など実行できるファイルは実行せずエクスプローラーで場所を表示します)
- `.md` ファイルをウィンドウにドラッグ & ドロップしても開けます
- コードブロックにマウスを乗せるとコピーボタンが出ます

### エディタとの組み合わせ

`mdv` はファイルの保存を検知して表示を更新するので、一度開いておけばエディタで保存するだけでプレビューが追従します。

**Vim** (`~/_vimrc`):

```vim
" <Leader>mv で編集中のファイルを mdv で開く (gVim でも黒い窓が出ない)
nnoremap <silent> <Leader>mv :call job_start(['mdv', expand('%:p')])<CR>
```

単に `:!mdv %` でも動きます (mdv はすぐ終了するので Vim は待たされません)。

**Neovim** (`init.lua`):

```lua
vim.keymap.set('n', '<Leader>mv', function()
  vim.fn.jobstart({ 'mdv', vim.fn.expand('%:p') }, { detach = true })
end, { desc = 'mdv でプレビュー' })
```

**nano など** — 先に `mdv note.md` で開いてから `nano note.md` で編集すれば、`Ctrl+O` で保存するたびに表示が更新されます。

## 対応している Markdown

- CommonMark + GitHub Flavored Markdown (表、タスクリスト、取り消し線、URL の自動リンク、脚注)
- GitHub のアラート構文 (`> [!NOTE]`、`> [!WARNING]` など)
- 数式 (`$...$`、`$$...$$`、` ```math `) — KaTeX で表示
- コードのシンタックスハイライト — highlight.js。主要な言語に加え Dockerfile・PowerShell・LaTeX・Verilog・x86 アセンブリなど 50 以上の追加言語
- 絵文字ショートコード (`:rocket:` → 🚀)
- 先頭の YAML front matter は表示しません
- 日本語の段落内の改行で余計な空白が入らないようにしています。`**「重要」**です` のような強調も効きます
- 文字コードは UTF-8 (BOM 有無)、UTF-16 (BOM 付き)、Shift_JIS などシステムの ANSI コードページを自動判別

Markdown 内の HTML はそのまま表示しますが、`<script>` やイベント属性 (`onclick` など) は実行されません (Content Security Policy で禁止)。

## 見た目を変える

`%APPDATA%\mdv\style.css` を作ると、ビューアと `mdv-pdf` の両方に適用されます (保存するとすぐ反映)。

```css
/* 文字の大きさと本文の最大幅 */
:root {
  --mdv-font-size: 16px;
  --mdv-max-width: 1000px;
}

/* ブルーテーマの背景色だけ変える */
:root[data-theme="blue"] {
  --bg: #001b3d;
}
```

主な変数: `--mdv-font` (本文フォント)、`--mdv-mono` (等幅フォント)、`--mdv-font-size`、`--mdv-line-height`、`--mdv-max-width`、各テーマの色 (`--bg`、`--fg`、`--link`、`--code-fg` など。一覧は [`mdv.css`](crates/mdv-core/assets/mdv.css) を参照)。

## mdv-pdf — PDF / HTML への書き出し

```powershell
mdv-pdf notes.md                         # notes.pdf を同じフォルダに作成 (A4・ライト)
mdv-pdf notes.md -o 提出用.pdf -p B5 -l  # B5 横
mdv-pdf notes.md -t blue -m 10mm         # ブルーテーマ、余白 10mm
mdv-pdf a.md b.md docs -o out            # まとめて out フォルダへ (フォルダは README)
mdv-pdf --html notes.md                  # 画像やフォントを埋め込んだ単一の HTML
```

| オプション | 内容 |
|---|---|
| `-o, --output <path>` | 出力ファイル (入力が複数ならフォルダ) |
| `--html` | PDF ではなく、1 ファイルで完結する HTML を出力 |
| `-t, --theme <name>` | `light` / `dark` / `blue` / `auto` (PDF の既定は light) |
| `-p, --paper <size>` | `A4` `A3` `A5` `B4` `B5` (JIS) `Letter` `Legal` `Tabloid`、または `182mmx257mm` のような指定 |
| `-l, --landscape` | 横向き |
| `-m, --margin <len>` | 余白。`15mm` / `20mm,15mm` / `上,右,下,左` (単位は mm, cm, in, pt, px) |
| `-s, --scale <factor>` | 拡大率 (`0.9` や `90%`) |
| `--no-page-numbers` | ページ番号 (`n / 総数`) を付けない |
| `--no-outline` | 見出しから PDF のしおりを作らない |
| `--css <file>` | 追加のスタイルシート |
| `--open` | 書き出したファイルを開く |

PDF は WebView2 (Chromium) の印刷機能で作るので、ビューアで見たものと同じレイアウト・フォントになります。見出しは PDF のしおりになり、タグ付き PDF として出力されます。
HTML への書き出しは WebView2 を使わないので Windows 以外でも動きます。

## 仕組み

```
crates/mdv-core   共通部分: Markdown → HTML 変換 (comrak)、テーマの CSS / JS、ページの組み立て、ファイルの配信
crates/mdv        ビューア mdv.exe (tao のウィンドウ + wry 経由の WebView2)
crates/mdv-pdf    書き出し mdv-pdf.exe (非表示の WebView2 で印刷 / HTML を直接生成)
```

- Markdown の変換は Rust 側で行い、コードハイライトと数式のスクリプトは文書に必要なときだけ読み込みます
- ウィンドウはテーマの背景色で先に表示してから内容を描くので、白く光ることがありません
- `mdv` は自分自身を親プロセスから切り離して起動し直す (ハンドルを継承しない) ので、Git Bash や vim の `:!` から呼んでもすぐ制御が戻ります。ターミナルを閉じてもウィンドウは残ります
- WebView2 のプロファイル (`%LOCALAPPDATA%\mdv\WebView2`) を共有するので、2 つ目以降のウィンドウはさらに速く開きます
- 設定 (前回のテーマやウィンドウサイズ) は `%LOCALAPPDATA%\mdv\state.txt` に保存されます

## 開発

```powershell
cargo test --workspace
cargo build --release
pwsh ci/smoke-test.ps1   # 実際にウィンドウを開いて表示・テーマ切替・自動更新・PDF 出力を確認
```

`cargo run -p mdv-core --example serve -- --port 8123` でブラウザから表示を確認できる開発用サーバーが起動します (`http://127.0.0.1:8123/<ファイルの絶対パス>`)。

リリースするときは、`Cargo.toml` の `version` と [CHANGELOG.md](CHANGELOG.md) を更新してから `v0.2.0` のようなタグを push します (GitHub の画面で同じ名前のタグのリリースを作っても構いません)。CI が x64 / ARM64 の両方を実機でテストし、zip とリリースノートを公開します。

## ライセンス

同梱しているサードパーティ製ソフトウェア (highlight.js、KaTeX、Rust のクレート、WebView2 SDK のローダー) のライセンスは [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt) にまとめています。
