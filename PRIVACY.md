# Privacy

Almond Camera Roll works on your PC. It has no account, collects no statistics, shows no ads and sends no photos or data to its developers.

## What it stores and where

- **In your photo folder**, in a `.almond` subfolder: index, thumbnails, albums, captions, text read from photos, places, people's names and numeric face data. If the folder is read-only, all of this goes into the app data instead.
- **In the app data**, in `%APPDATA%\io.github.offluke.almond`: settings and the phone access key.

Face data is used to group photos of the same person and is sensitive. If you share or copy your photo folder, remember that `.almond` contains it.

## Network

With phone access off, Almond accepts no connections. When you turn it on, the PC shows your photos, read-only, to anyone who has the code and is on your home network, or on a private network (VPN) you have set up yourself. The connection uses HTTP, which is not encrypted, so enable it only on networks you trust. Anyone with the code can see the library: do not share it. You can revoke it with **Disconnect all phones…**.

The **detailed map** in Places is off until you turn it on. While it is on, roads, streets and buildings are downloaded from [OpenFreeMap](https://openfreemap.org), so that service can see your IP address and the areas you look at. Your photos and their locations are never sent. Turn it off with the globe button on the map: Almond then uses its built-in map, which needs no Internet. Phones have their own setting.

**Updates.** When Almond opens, and once a day while it stays open, it asks GitHub whether there is a new version. GitHub can see your IP address and that the request comes from Almond; nothing about you or your photos is sent. The new version is downloaded from GitHub only when you press **Update**. You can turn the check off in **Settings**.

The buttons in the About window open web pages only when you press them. Donations are handled by GitHub Sponsors or Ko-fi, each under its own privacy policy.

## Deleting everything

Uninstall Almond, then delete `.almond` from your photo folder and `io.github.offluke.almond` from `%APPDATA%`. This also removes albums, captions and edits. Your original photos remain.
