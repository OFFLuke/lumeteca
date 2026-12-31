# Prima di rendere pubblica la repository

## Da fare una volta sola

- [ ] Cercare “Lumeteca” tra i marchi registrati ([TMview](https://www.tmdn.org/tmview/)) e sul web.
- [ ] Attivare [GitHub Sponsors](https://github.com/sponsors) per OFFLuke. Richiede dati personali, conto bancario e verifica in due passaggi: li inserisce solo il titolare dell'account.
- [ ] Quando la pagina Sponsors è attiva, mettere `DONATIONS_OPEN` a `true` in `src/lib/project.ts`. Fino ad allora il pulsante nell'app resta nascosto.
- [ ] Verificare con un commercialista come dichiarare le donazioni ricevute.
- [ ] Provare l'installer su un PC senza strumenti di sviluppo: installazione, accesso da iPhone, aggiornamento, disinstallazione.
- [ ] In `.github/dependabot.yml` togliere le righe `open-pull-requests-limit: 0`, così GitHub propone gli aggiornamenti delle dipendenze.
- [ ] Provare la barra laterale su Windows 10, dove manca l'effetto trasparente.
- [ ] Rendere pubblica la repository: *Settings → General → Danger Zone*.
- [ ] Subito dopo, attivare *Settings → Advanced Security → Private vulnerability reporting* e proteggere il branch `main`.

## A ogni versione

1. Aggiorna la versione in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` e `package.json`, poi `CHANGELOG.md`.
2. Se sono cambiate le dipendenze, lancia `npm run licenze`.
3. Crea il tag:

   ```powershell
   git tag v0.1.0
   git push origin v0.1.0
   ```

4. GitHub compila l'installer e prepara una bozza nella pagina dei rilasci. Provalo, poi pubblica la bozza.

L'installer non è firmato, quindi Windows mostra un avviso. Un certificato di firma lo riduce e si può aggiungere in seguito.
