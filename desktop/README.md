# Mail Evidence for Windows

## EN

Extract the entire ZIP into a new folder. Run `mail-desktop.exe` on x64 for the interface in the GIFs. Mail searches, attachment previews, original headers and findings are available in this interface. Use `MailEvidence.exe` for Classic. Use Classic for the complete reader, including its HTML viewer, and all previously released input and export options. The `compact` download requires the matching .NET 10 Desktop Runtime.

| Capability | GPUI | Classic |
| --- | --- | --- |
| Windows | x64 | x64 |
| Interface languages | English, 한국어 | 16 languages |
| Inbox.mbox + Sent.mbox | Yes | Yes |
| EML / MSG / PST / OST | Yes | Yes |
| CSV / EML | Yes | Yes |
| Disk images and attachment previews | Yes | Yes |

Settings → **Open Classic** starts a separate window. In the File menu, **Reopen sources in Classic** passes the loaded files by path. The files are read again. Check their hashes before comparing results. Image extracts, filters, bookmarks and selection state are not transferred. For an image, open it again in Classic.

## KO

ZIP을 새 폴더에 모두 푼 후 x64에서 `mail-desktop.exe`를 실행하면 GIF에 나온 화면이 열립니다. 한국어와 영어를 지원합니다. 16개 언어를 지원하는 기존 앱은 `MailEvidence.exe`입니다. HTML 본문을 포함한 기존 메일 뷰어와 이전 버전의 모든 입력·내보내기 옵션은 Classic에서 사용할 수 있습니다. `compact` 패키지는 운영체제 아키텍처에 맞는 .NET 10 데스크톱 런타임이 필요합니다.

설정에서 **기존 앱 열기**를 누르면 별도 창이 열립니다. 파일 메뉴의 **기존 앱에서 원본 다시 열기**는 분석을 마친 파일 경로만 전달합니다. 원본을 새로 읽으므로 결과를 대조하기 전에 해시를 확인하세요. 디스크 이미지에서 추출한 파일, 필터, 북마크와 선택 위치는 전달하지 않습니다. 이미지는 기존 앱에서 다시 선택하세요.

## JA

ZIP を新しいフォルダーに展開し、x64 で `mail-desktop.exe` を起動すると GIF と同じ画面が開きます。対応言語は韓国語と英語です。日本語を含む 16 言語に対応した従来版は `MailEvidence.exe` です。HTML 本文を含む従来のメールビューアーと、これまでの入力・エクスポート機能は Classic で利用できます。 `compact` 版には対応する .NET 10 Desktop Runtime が必要です。

設定の **Open Classic** で別のウィンドウを開きます。ファイルメニューの **Reopen sources in Classic** は読み込んだファイルのパスを渡します。再読込後にハッシュを確認してください。ディスクイメージからの抽出ファイル、フィルター、ブックマーク、選択位置は引き継ぎません。イメージは Classic で再選択してください。

## Building from the repository root

Use Windows x64, Visual Studio C++ Build Tools and the Windows SDK, Rust stable (MSVC), .NET 10 SDK, PowerShell 7 and Python 3.11 or later. For a complete release, build the [native EWF library](../third_party/ntfs-tracer/modules/EvidenceImage/Logical/Native/README.md) first. Build the x64 DLL.

```powershell
./desktop/build.ps1 -Test
./desktop/package.ps1 -OutputDirectory artifacts/windows-release
```

For public builds, use a checkout, `CARGO_HOME` and `-TargetDir` outside the Windows user profile. Rust and native code can embed build paths in executables. The packaging check warns if it finds the current profile path in a binary.

The package command runs the desktop tests and combines the Classic packages and new executable. Keep the worker files and notices in the same directory. The normal build excludes capture code. For the README, use Python 3.12 and Pillow 11.0.0. The language pages share English recordings from the synthetic fixtures.

```powershell
./tools/readme/update.ps1 -Check
./tools/readme/update.ps1
./tools/readme/update.ps1 -Only mail-search
```

The scenes, pointer positions, translated image descriptions and playback speed are stored in `tools/readme/gallery.json`. The full capture regenerates one overview and four detail clips. The generator stages and verifies assets before replacing them. It updates only marked media slots and the language links in the README.
