# Mail Evidence for Windows

## EN

Extract the Windows x64 ZIP into a new folder. Run **mail-desktop.exe**. Choose **standalone** for the included runtime, or **compact** with .NET 10 Desktop Runtime x64. Both editions include the CLI and background workers. Keep them with the application.

Use the pin next to the subject to keep a message at the top. In **Attachments**, preview documents and images, browse archive listings or read text excerpts. **Body → HTML → Open HTML** uses WebView2 with external resources and scripts blocked. **Save evidence** includes a verification manifest.

## KO

Windows x64 ZIP을 새 폴더에 모두 풀고 **mail-desktop.exe**를 실행하세요. **standalone**에는 런타임이 포함돼 있습니다. **compact**에는 .NET 10 데스크톱 런타임 x64가 필요합니다.

제목 옆의 핀으로 메일을 상단에 고정할 수 있습니다. 첨부 탭에서 문서와 이미지, 압축 파일 목록, 텍스트의 앞부분을 확인하세요. HTML 원문은 외부 리소스와 스크립트를 차단한 WebView2 창에서 볼 수 있습니다. **근거 저장**에는 검증 기록이 포함됩니다.

## JA

Windows x64 用 ZIP を新しいフォルダーに展開し、**mail-desktop.exe** を実行します。**standalone** はランタイム同梱版です。**compact** には .NET 10 Desktop Runtime x64 が必要です。

件名の横のピンでメールを固定できます。添付ファイルのタブで文書や画像、アーカイブの一覧、テキストの先頭部分を確認できます。HTML 表示では外部リソースとスクリプトをブロックします。

Both editions support 16 interface languages. Some labels are machine translated. Untranslated diagnostics use English.

## Building from the repository root

Use Windows x64, Visual Studio C++ Build Tools and the Windows SDK, Rust stable (MSVC), .NET 10 SDK, PowerShell 7 and Python 3.11 or later. For a complete release, build the [native EWF library](../third_party/ntfs-tracer/modules/EvidenceImage/Logical/Native/README.md) first. Build the x64 DLL.

```powershell
./desktop/build.ps1 -Test
./desktop/package.ps1 -OutputDirectory artifacts/windows-release
```

For public builds, use a checkout, `CARGO_HOME` and `-TargetDir` outside the Windows user profile. Rust and native code can embed build paths in executables. The packaging command remaps compiler paths and checks every ZIP entry plus worker binaries before publication. It rejects packages containing local build paths.

The package command runs the desktop tests and packages the desktop application with its workers. Keep the worker files and notices in the same directory. The normal build excludes capture code. For the README, use Python 3.12 and Pillow 11.0.0. The language pages share English recordings from the synthetic fixtures.

```powershell
./tools/readme/update.ps1 -Check
./tools/readme/update.ps1
./tools/readme/update.ps1 -Only mail-search
```

The scenes, pointer positions, translated image descriptions and playback speed are stored in `tools/readme/gallery.json`. The full capture regenerates one overview and four detail clips. The generator stages and verifies assets before replacing them. It updates only marked media slots and the language links in the README.
