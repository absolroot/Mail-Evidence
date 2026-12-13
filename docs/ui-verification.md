# Windows UI verification

Use PowerShell 7 on Windows x64. Prepare the [test fixtures](../tests/fixtures/README.md) for optional PST and OST reference checks. The normal regression suite exercises the desktop and the same mail bridge that ships with the application.

    ./desktop/build.ps1 -Test
    ./tools/readme/update.ps1 -Check

Run the [capture workflow](../tools/readme/update.ps1) without arguments to record the full walkthrough and four feature clips with the English sample mailbox. Rendering uses a hidden window.

Check the attachment list with an image, a document, an archive and a text attachment. Open the original bytes, then return to the same message. Pin a message from a later page, change the sort order, restart and unpin it. The bookmark must keep its own state.
