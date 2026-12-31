<p align="center"><img src="public/logo.png" width="112" alt=""></p>
<h1 align="center">Lumeteca</h1>
<p align="center">Le tue foto e i tuoi video, sul tuo PC. Per Windows, gratuita e con codice aperto.</p>
<p align="center"><a href="https://github.com/OFFLuke/lumeteca/releases/latest"><b>Scarica</b></a> · <a href="README.en.md">English</a> · <a href="CHANGELOG.md">Novità</a></p>

Lumeteca apre una cartella di foto e video, per esempio quella esportata dall'iPhone o da iCloud, e la trasforma in una libreria da sfogliare. Non serve un account e i file originali non vengono spostati.

![La libreria di Lumeteca](docs/lumeteca-libreria.png)

## Cosa fa

- **Sfoglia** per anni, mesi, giorni o tutto insieme, con le foto vicine sempre a portata nel visore.
- **Riconosce** Live Photo, ritratti, panoramiche, RAW, slow motion, time-lapse e video cinema.
- **Cerca** per persona, luogo, data, tipo, parola chiave e testo scritto nelle foto.
- **Organizza** con album, album smart, preferiti, foto nascoste, didascalie e parole chiave.
- **Raggruppa** persone, luoghi e ricordi. Il riconoscimento dei volti gira sul PC.
- **Modifica** luce, colore, ritaglio e rotazione senza toccare il file originale.
- **Trova i duplicati** e li unisce.
- **Importa ed esporta** da telefono, scheda o cartella.
- **Mostra le foto su iPhone** dal browser, in casa o fuori con Tailscale.

## Installazione

Serve Windows 10 o 11 a 64 bit. Non servono permessi di amministratore.

1. Scarica l'installer dalla [pagina dei rilasci](https://github.com/OFFLuke/lumeteca/releases/latest) e aprilo.
2. Windows può mostrare “PC protetto da Windows”, perché l'installer non ha una firma digitale a pagamento. Prima di continuare puoi confrontare la sua impronta con `SHA256SUMS.txt`, pubblicato accanto:

   ```powershell
   Get-FileHash .\Lumeteca_*_x64-setup.exe
   ```

   Se coincide, scegli **Ulteriori informazioni → Esegui comunque**.
3. Apri Lumeteca e scegli la cartella con le foto.

Per le anteprime di alcuni video è utile avere [FFmpeg](https://ffmpeg.org) installato. Le foto HEIC dell'iPhone richiedono le estensioni HEIF e HEVC del Microsoft Store.

L'interfaccia per ora è solo in italiano.

## Vedere le foto da iPhone

1. Apri **iPhone…** nella barra laterale e attiva **Vedi le foto su iPhone**. Se Windows chiede l'accesso alla rete, consenti le reti private.
2. Inquadra il codice con la fotocamera. Fuori casa serve [Tailscale](https://tailscale.com) sul PC e sull'iPhone.
3. In Safari scegli **Condividi → Aggiungi alla schermata Home**.

Il PC dev'essere acceso, ma Lumeteca può restare chiusa: quando l'accesso è attivo, un piccolo server senza finestra parte con Windows. L'accesso è spento finché non lo attivi, è in sola lettura e non mostra le foto nascoste o eliminate. **Scollega tutti i telefoni…** annulla i codici già usati.

**Il telefono non si collega?** Se hai rifiutato la richiesta di Windows, il firewall blocca l'app. Apri *Sicurezza di Windows → Firewall e protezione rete → Consenti app tramite firewall* e consenti Lumeteca sulle reti private. Questa modifica richiede un amministratore.

## Privacy

Foto, volti, luoghi e testi restano sul PC. Lumeteca non raccoglie statistiche e non invia nulla. I dettagli sono in [PRIVACY.md](PRIVACY.md).

## Sostieni il progetto

Lumeteca è gratuita e resterà completa per tutti. Se ti è utile puoi fare una donazione con [GitHub Sponsors](https://github.com/sponsors/OFFLuke): è facoltativa e non sblocca funzioni.

## Sviluppo

Servono [Node.js](https://nodejs.org) 22.12 o più recente, [Rust](https://rustup.rs) stabile e gli strumenti C++ di Visual Studio.

```powershell
npm ci
npm run tauri dev      # avvia in sviluppo
npm run check          # controlla l'interfaccia
npm run pacchetto      # crea l'installer
```

L'app è fatta con Tauri 2, Rust, Svelte 5 e SQLite. Per partecipare leggi [CONTRIBUTING.md](CONTRIBUTING.md).

## Licenza

[MIT](LICENSE). I componenti inclusi hanno le proprie licenze, raccolte in [LICENZE-TERZE-PARTI.txt](LICENZE-TERZE-PARTI.txt).

Lumeteca è un progetto indipendente, non affiliato ad Apple Inc. né da essa approvato. iPhone, iCloud, Live Photo e Safari sono marchi di Apple Inc., citati solo per indicare la compatibilità.
