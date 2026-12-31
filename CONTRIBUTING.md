# Partecipare a Lumeteca

Segnalazioni e proposte vanno nelle [issue](https://github.com/OFFLuke/lumeteca/issues). Per una modifica grande, aprine una prima di scrivere il codice.

1. Fai un fork e crea un branch, per esempio `fix/data-video`.
2. Tieni la modifica piccola e aggiungi un test quando cambi il motore in `src-tauri`.
3. Lancia `npm run check` e, in `src-tauri`, `cargo test --lib`.
4. Se cambi le dipendenze, lancia `npm run licenze`. Accettiamo solo licenze compatibili con MIT, quindi niente GPL o AGPL.
5. Apri la pull request spiegando cosa cambia e come l'hai provato.

## Regole del progetto

- I file originali non si modificano mai.
- Niente foto private, nomi o percorsi personali nel codice, nei test o nelle issue.
- Nessun dato lascia il PC senza una scelta esplicita di chi usa l'app.
- Icone, nomi e grafica devono essere originali: non copiare risorse di Apple o di altre app.

Inviando un contributo accetti di distribuirlo con la licenza [MIT](LICENSE).
