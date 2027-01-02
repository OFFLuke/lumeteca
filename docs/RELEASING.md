# Before making the repository public

## Once

- [ ] Search for “Almond” among registered trademarks ([TMview](https://www.tmdn.org/tmview/)) and on the web.
- [ ] Enable [GitHub Sponsors](https://github.com/sponsors) for OFFLuke. It needs personal details, a bank account and two-factor authentication, entered only by the account owner.
- [ ] Once the Sponsors page is live, set `githubSponsors` to `true` in `src/lib/donations.json` and add the link to `README.md`.
- [x] Ko-fi page set in `src/lib/donations.json`, `.github/FUNDING.yml` and `README.md`.
- [ ] Check that the Ko-fi page accepts payments (PayPal or Stripe connected).
- [ ] Ask an accountant how to declare donations.
- [ ] Try the installer downloaded from a browser, and phone access from a real phone.
- [ ] Check the sidebar on Windows 10, which has no transparency effect.
- [ ] Remove the `open-pull-requests-limit: 0` lines from `.github/dependabot.yml`, so GitHub proposes dependency updates.
- [x] Make the repository public: *Settings → General → Danger Zone*.
- [x] Right after, enable *Settings → Advanced Security → Private vulnerability reporting* and protect the `main` branch.

## For every version

1. Update the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`, then `CHANGELOG.md`.
2. If dependencies changed, run `npm run licenses`.
3. Create the tag:

   ```powershell
   git tag v0.3.0
   git push origin v0.3.0
   ```

4. GitHub builds and tests the installer, then prepares a draft on the releases page. Try it, then publish the draft.

Publishing the draft is what offers the update to everyone who has Almond. The app looks for the file ending in `_x64-setup.exe` in the latest release and checks it against the SHA-256 digest GitHub calculates, so do not rename or replace it.

The installer is not signed, so Windows shows a warning. A signing certificate reduces it and can be added later.
