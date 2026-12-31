# Privacy

Lumeteca lavora sul tuo PC. Non ha un account, non raccoglie statistiche, non mostra pubblicità e non invia foto o dati agli sviluppatori.

## Cosa salva e dove

- **Nella cartella delle foto**, in una sottocartella nascosta `.lumeteca`: indice, miniature, album, didascalie, testi letti nelle foto, luoghi, nomi delle persone e dati numerici dei volti. Se la cartella è in sola lettura, tutto questo va nei dati dell'app.
- **Nei dati dell'app**, in `%APPDATA%\io.github.offluke.lumeteca`: impostazioni e chiave di accesso da iPhone.

I dati dei volti servono a raggruppare le foto della stessa persona e sono informazioni delicate: se condividi o copi la cartella delle foto, ricordati che `.lumeteca` li contiene.

## Rete

Con l'accesso da iPhone spento, Lumeteca non accetta collegamenti. Quando lo attivi, il PC mostra le foto in sola lettura a chi ha il codice, nella rete di casa o in quella Tailscale. In casa il collegamento usa HTTP, che non è cifrato: attivalo solo su reti di cui ti fidi. Chi ha il codice vede la libreria, quindi non condividerlo; puoi annullarlo con **Scollega tutti i telefoni…**.

I pulsanti in Informazioni aprono pagine web solo quando li premi. Le donazioni sono gestite da GitHub, con le sue regole sulla privacy.

## Cancellare tutto

Disinstalla Lumeteca, poi elimina `.lumeteca` dalla cartella delle foto e `io.github.offluke.lumeteca` da `%APPDATA%`. In questo modo perdi anche album, didascalie e modifiche; le foto originali restano.
