# RSS Deck

Windows向けRSS Readerのプロジェクトです。

- UI: Svelte 5 / TypeScript / Vite
- デスクトップ: Tauri 2 / Rust / Windows MSVC x64

必要な開発ツールを準備した後、PowerShellで実行します。

```powershell
cd frontend
npm.cmd ci
npm.cmd run desktop:dev
```

開発アプリを閉じてから、リリースビルドします。

```powershell
npm.cmd run desktop:build
```

出力: `backend/target/release/rss-deck.exe`。実行にはWebView2 Runtimeが必要です。
