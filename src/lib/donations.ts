import pages from "./donations.json";

/**
 * Le pagine per donare, in donations.json. Un pulsante compare solo se la sua pagina esiste:
 * `githubSponsors` va a true quando GitHub Sponsors è attivo, `koFi` è il nome della pagina Ko-fi.
 */
export const SPONSORS_OPEN: boolean = pages.githubSponsors;
export const KOFI_OPEN: boolean = pages.koFi !== "";
export const DONATIONS_OPEN = SPONSORS_OPEN || KOFI_OPEN;
