# Mail Evidence for Windows

## EN

Extract the entire ZIP into a new folder and run `mail-desktop.exe` on Windows x64. In **Body → HTML → Open HTML**, the selected part opens in an offline WebView2 window. Embedded images are available. External resources and scripts are blocked. **Save evidence** exports the selected message or attachment with a verification manifest. `MailEvidence.exe` opens Classic. The `compact` download requires the .NET 10 Desktop Runtime.

Choose the language by its native name in Settings. Some new labels use machine translations. Untranslated diagnostics fall back to English.

| Capability | GPUI | Classic |
| --- | --- | --- |
| Windows | x64 | x64 |
| Interface languages | 16 languages | 16 languages |
| Inbox.mbox + Sent.mbox | Yes | Yes |
| EML / MSG / PST / OST | Yes | Yes |
| CSV / EML / PST and OST evidence | Yes | Yes |
| HTML layout | Offline (WebView2) | WebView2 |
| Disk images and attachment previews | Yes | Yes |

Settings → **Open Classic** starts a separate window. In the File menu, **Reopen sources in Classic** passes the loaded files by path. The files are read again. Check their hashes before comparing results. Image extracts, filters, bookmarks and selection state are not transferred. For an image, open it again in Classic.

## KO

Windows x64에서 ZIP을 새 폴더에 풀고 `mail-desktop.exe`를 실행하세요. **본문 → HTML → HTML 창 열기**로 선택한 본문을 오프라인 WebView2 창에서 볼 수 있습니다. 내장 이미지를 표시하며 외부 리소스와 스크립트를 차단합니다. **근거 저장**을 누르면 선택한 메일이나 첨부 파일과 검증 기록을 함께 저장합니다. 기존 앱은 `MailEvidence.exe`입니다. `compact`에는 .NET 10 데스크톱 런타임이 필요합니다.

설정에서 언어 이름을 눌러 16개 언어 중 하나를 선택할 수 있습니다. 일부 새 문구에는 기계 번역을 적용했으며 번역되지 않은 진단 메시지는 영어로 표시됩니다.

설정에서 **기존 앱 열기**를 누르면 별도 창이 열립니다. 파일 메뉴의 **기존 앱에서 원본 다시 열기**는 분석을 마친 파일 경로만 전달합니다. 원본을 새로 읽으므로 결과를 대조하기 전에 해시를 확인하세요. 디스크 이미지에서 추출한 파일, 필터, 북마크와 선택 위치는 전달하지 않습니다. 이미지는 기존 앱에서 다시 선택하세요.

## JA

Windows x64 で ZIP を新しいフォルダーに展開し、`mail-desktop.exe` を起動します。本文の HTML 表示から、埋め込み画像を含むオフラインの WebView2 ウィンドウを開けます。外部リソースとスクリプトはブロックされます。選択したメールや添付ファイルを検証用マニフェストと一緒に保存できます。従来版は `MailEvidence.exe` です。`compact` には .NET 10 Desktop Runtime が必要です。

設定の言語名を選択すると、16 言語から表示言語を切り替えられます。新しい項目の一部は機械翻訳です。未翻訳の診断メッセージは英語で表示されます。

設定の **Open Classic** で別のウィンドウを開きます。ファイルメニューの **Reopen sources in Classic** は読み込んだファイルのパスを渡します。再読込後にハッシュを確認してください。ディスクイメージからの抽出ファイル、フィルター、ブックマーク、選択位置は引き継ぎません。イメージは Classic で再選択してください。

## Building from the repository root

Use Windows x64, Visual Studio C++ Build Tools and the Windows SDK, Rust stable (MSVC), .NET 10 SDK, PowerShell 7 and Python 3.11 or later. For a complete release, build the [native EWF library](../third_party/ntfs-tracer/modules/EvidenceImage/Logical/Native/README.md) first. Build the x64 DLL.

```powershell
./desktop/build.ps1 -Test
./desktop/package.ps1 -OutputDirectory artifacts/windows-release
```

For public builds, use a checkout, `CARGO_HOME` and `-TargetDir` outside the Windows user profile. Rust and native code can embed build paths in executables. The packaging command remaps compiler paths and checks every ZIP entry plus worker binaries before publication. It rejects packages containing local build paths.

The package command runs the desktop tests and combines the Classic packages and new executable. Keep the worker files and notices in the same directory. The normal build excludes capture code. For the README, use Python 3.12 and Pillow 11.0.0. The language pages share English recordings from the synthetic fixtures.

```powershell
./tools/readme/update.ps1 -Check
./tools/readme/update.ps1
./tools/readme/update.ps1 -Only mail-search
```

The scenes, pointer positions, translated image descriptions and playback speed are stored in `tools/readme/gallery.json`. The full capture regenerates one overview and four detail clips. The generator stages and verifies assets before replacing them. It updates only marked media slots and the language links in the README.
