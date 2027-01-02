<p align="center"><img src="public/logo.png" width="112" alt=""></p>
<h1 align="center">Almond Camera Roll</h1>
<p align="center">Your photos and videos, on your own PC. Free and open source, for Windows.</p>
<p align="center"><a href="https://github.com/OFFLuke/almond-camera-roll/releases/latest"><b>Download</b></a> · <a href="CHANGELOG.md">Changelog</a></p>

Almond Camera Roll opens a folder of photos and videos, such as an iPhone or iCloud export, and turns it into a library you can browse. No account is needed and your original files stay where they are.

> Available in English, Italian, Spanish, French, German and Brazilian Portuguese. The app follows the language of Windows; you can change it in **Settings…**.

![The Almond library](docs/library.jpg)

## Features

- **Browse** by year, month, day or everything at once, with nearby photos always in reach in the viewer.
- **Recognises** Live Photos, portraits, panoramas, RAW, slow motion, time-lapse and cinematic video.
- **Search** by person, place, date, type, keyword and text inside photos.
- **Organise** with albums, smart albums, favourites, hidden photos, captions and keywords.
- **Group** people, places and memories. Face recognition runs on your PC.
- **Edit** light, colour, crop and rotation without touching the original file.
- **Find duplicates** and merge them.
- **Import and export** from a phone, card or folder.
- **View your photos on your phone** (iPhone or Android) in the browser, on your home network.

## Screenshots

| Viewer and photo details | Editor |
| --- | --- |
| ![Viewer and photo details](docs/viewer.jpg) | ![Editor](docs/editor.jpg) |

| Filters | Crop and straighten |
| --- | --- |
| ![Filters](docs/filters.jpg) | ![Crop and straighten](docs/crop.jpg) |

| People | Places, with the optional detailed map |
| --- | --- |
| ![People](docs/people.jpg) | ![Places](docs/places.jpg) |

| Memories | Months |
| --- | --- |
| ![Memories](docs/memories.jpg) | ![Months](docs/months.jpg) |

| Search | Duplicates |
| --- | --- |
| ![Search](docs/search.jpg) | ![Duplicates](docs/duplicates.jpg) |

On the phone, in the browser:

<p>
  <img src="docs/iphone-library.jpg" width="24%" alt="Library on the iPhone">
  <img src="docs/iphone-viewer.jpg" width="24%" alt="A photo open on the iPhone">
  <img src="docs/iphone-collections.jpg" width="24%" alt="Collections on the iPhone">
  <img src="docs/iphone-search.jpg" width="24%" alt="Search on the iPhone">
</p>

## Installation

You need 64-bit Windows 10 or 11. Administrator rights are not required.

1. Download the installer from the [releases page](https://github.com/OFFLuke/almond-camera-roll/releases/latest) and open it.
2. Windows may show “Windows protected your PC”, because the installer has no paid code signature. Before continuing, you can compare its hash with `SHA256SUMS.txt`, published next to it:

   ```powershell
   Get-FileHash .\Almond-Camera-Roll_*_x64-setup.exe
   ```

   If they match, choose **More info → Run anyway**.
3. Open Almond and choose your photo folder.

**Updating.** From the version after 0.3.0, Almond tells you when a new version is out: press **Update** in **Settings…** and it does the rest. From 0.3.0 or 0.2.0, download the new installer and open it, without uninstalling. Your photos, albums, people and edits stay.

[FFmpeg](https://ffmpeg.org) is useful for the thumbnails of some videos. iPhone HEIC photos need the HEIF and HEVC extensions from the Microsoft Store.

## Viewing photos on your phone

1. Open **Phone…** in the sidebar and turn on **View your photos on your phone**. If Windows asks for network access, allow private networks.
2. With the phone on the same home network, scan the code with the camera.
3. In the browser menu (on iPhone: **Share**) choose **Add to Home Screen**.

The PC must be on, but Almond can stay closed: while access is enabled, a small windowless server starts with Windows. Access is off until you enable it, is read-only and never shows hidden or deleted photos. **Disconnect all phones…** revokes the codes already used.

**Away from home?** Almond only works on your home network and needs nothing else. If you also want your photos elsewhere without setting up a server, a private network app such as [Tailscale](https://tailscale.com) is one option. It is a separate service, not part of Almond. With it running on both devices, press **Copy link** and, in the link, replace the PC's address with the one Tailscale gives it.

**The phone does not connect?** If you declined the Windows prompt, the firewall is blocking the app. Open *Windows Security → Firewall & network protection → Allow an app through firewall* and allow Almond on private networks. This change needs an administrator.

## Privacy

Photos, faces, places and text stay on your PC. Almond collects no statistics and never sends your photos. The detailed map is optional and off by default. See [PRIVACY.md](PRIVACY.md) for details.

## Support the project

Almond is free and will stay complete for everyone. If you find it useful you can donate on [Ko-fi](https://ko-fi.com/sickoo). Donations are optional and unlock nothing.

## Development

You need [Node.js](https://nodejs.org) 22.12 or later, stable [Rust](https://rustup.rs) and the Visual Studio C++ tools.

```powershell
npm ci
npm run tauri dev      # run in development
npm run check          # check the interface
npm run package        # build the installer
```

The app is built with Tauri 2, Rust, Svelte 5 and SQLite. To take part, read [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

[MIT](LICENSE). Bundled components keep their own licences, collected in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt). The photos in the screenshots are by [Unsplash photographers](docs/PHOTO-CREDITS.md).

Almond is an independent project, not affiliated with or endorsed by Apple Inc. iPhone, iCloud, Live Photo and Safari are trademarks of Apple Inc., mentioned only to describe compatibility.
