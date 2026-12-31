# Privacy

Lumeteca works on your PC. It has no account, collects no statistics, shows no ads and sends no photos or data to its developers.

## What it stores and where

- **In your photo folder**, in a `.lumeteca` subfolder: index, thumbnails, albums, captions, text read from photos, places, people's names and numeric face data. If the folder is read-only, all of this goes into the app data instead.
- **In the app data**, in `%APPDATA%\io.github.offluke.lumeteca`: settings and the iPhone access key.

Face data is used to group photos of the same person and is sensitive. If you share or copy your photo folder, remember that `.lumeteca` contains it.

## Network

With iPhone access off, Lumeteca accepts no connections. When you turn it on, the PC shows your photos, read-only, to anyone who has the code and is on your home network, or on a private network (VPN) you have set up yourself. The connection uses HTTP, which is not encrypted, so enable it only on networks you trust. Anyone with the code can see the library: do not share it. You can revoke it with **Scollega tutti i telefoni…**.

The buttons in the About window open web pages only when you press them. Donations are handled by GitHub Sponsors or Ko-fi, each under its own privacy policy.

## Deleting everything

Uninstall Lumeteca, then delete `.lumeteca` from your photo folder and `io.github.offluke.lumeteca` from `%APPDATA%`. This also removes albums, captions and edits. Your original photos remain.
