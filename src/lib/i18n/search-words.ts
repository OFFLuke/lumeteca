// Parole che la ricerca capisce in ogni lingua. I mesi e i nomi delle sezioni non servono qui:
// vengono da Intl e dai testi dell'interfaccia. Accenti e maiuscole non contano.
import type { Section } from "../state.svelte";
import { language, type Language } from ".";

export type RelativeDay =
  | "today" | "yesterday" | "beforeYesterday" | "thisWeek" | "lastWeek" | "last7Days" | "thisMonth" | "lastMonth" | "thisYear" | "lastYear";

export interface SearchWords {
  types: Partial<Record<Section, string>>;
  photo: string;
  edited: string;
  seasons: { spring: string; summer: string; autumn: string; winter: string };
  /** `august15` ha un nome solo in alcune lingue */
  feasts: { christmas: string; newYear: string; valentine: string; halloween: string; august15?: string };
  relative: Record<RelativeDay, string>;
  /** parole da ignorare, separate da spazi */
  stopwords: string;
  /** articoli e preposizioni che si attaccano con l'apostrofo */
  elision?: RegExp;
}

// gli elenchi sono separati da virgole
const WORDS: Record<Language, SearchWords> = {
  it: {
    types: {
      favorites: "preferito,preferita,preferite",
      videos: "filmato,filmati",
      selfies: "autoscatto,autoscatti",
      screenshots: "schermata,schermate,screenshot,istantanea,istantanee,istantanea schermo",
      panoramas: "panoramica,panorama,panorami",
      portraits: "ritratto",
      "long-exposure": "lunghe esposizioni",
      timelapse: "timelapse",
      "slow-motion": "rallentatore,slowmotion",
      cinematic: "cinematografico,cinematografici",
      bursts: "sequenza,raffica,raffiche",
      "screen-recordings": "registrazione schermo,registrazione dello schermo,registrazioni dello schermo",
      "dual-camera": "acquisizioni doppie",
    },
    photo: "foto,fotografia,fotografie",
    edited: "modificata,modificate,modificato,modificati",
    seasons: { spring: "primavera", summer: "estate", autumn: "autunno", winter: "inverno" },
    feasts: { christmas: "natale", newYear: "capodanno", valentine: "san valentino", halloween: "halloween", august15: "ferragosto" },
    relative: {
      today: "oggi", yesterday: "ieri", beforeYesterday: "altro ieri",
      thisWeek: "questa settimana", lastWeek: "settimana scorsa,scorsa settimana", last7Days: "ultima settimana",
      thisMonth: "questo mese", lastMonth: "mese scorso,scorso mese",
      thisYear: "quest'anno,questo anno", lastYear: "anno scorso,scorso anno",
    },
    stopwords: "a ad al allo alla ai agli alle con da dal dallo dalla dai dalle di del dello della dei degli delle e ed i il in la le lo gli nel nello nella nei negli nelle per su sul sullo sulla sui sulle un uno una",
    elision: /^(?:l|d|un|al|dal|del|nel|sul|all|dall|dell|nell|sull)['’](?=.)/i,
  },
  en: {
    types: {
      favorites: "favorite,favourite,favourites",
      videos: "video,movie,movies,clip,clips",
      selfies: "selfie",
      screenshots: "screenshot,screen shot,screen shots",
      panoramas: "panorama,pano,panos,panoramic",
      portraits: "portrait",
      "long-exposure": "long exposures",
      timelapse: "timelapse,timelapses,time lapses",
      "slow-motion": "slow mo,slowmo,slomo,slo mo,slow motion",
      cinematic: "cinematic",
      bursts: "burst",
      "screen-recordings": "screen recording",
      "dual-camera": "dual captures",
    },
    photo: "photo,photos,picture,pictures,pic,pics",
    edited: "edited",
    seasons: { spring: "spring", summer: "summer", autumn: "autumn,fall", winter: "winter" },
    feasts: { christmas: "christmas,xmas", newYear: "new year,new years,new year's eve,new year's day", valentine: "valentine,valentines,valentine's day", halloween: "halloween" },
    relative: {
      today: "today", yesterday: "yesterday", beforeYesterday: "day before yesterday",
      thisWeek: "this week", lastWeek: "last week", last7Days: "past week,last 7 days",
      thisMonth: "this month", lastMonth: "last month", thisYear: "this year", lastYear: "last year",
    },
    stopwords: "a an and at by for from in of on the to with",
  },
  es: {
    types: {
      favorites: "favorito,favorita,favoritas",
      videos: "video,filmación,filmaciones",
      selfies: "selfie,autofoto,autofotos",
      screenshots: "captura,capturas,captura de pantalla,pantallazo,pantallazos,screenshot",
      panoramas: "panorámica,panorama,panoramas",
      portraits: "retrato",
      "long-exposure": "larga exposición,exposición larga",
      timelapse: "timelapse,cámara rápida",
      "slow-motion": "cámara lenta,slow motion",
      cinematic: "cine,cinematográfico,cinematográficos",
      bursts: "ráfaga",
      "screen-recordings": "grabación de pantalla,grabación,grabaciones",
      "dual-camera": "capturas dobles",
    },
    photo: "foto,fotos,fotografía,fotografías",
    edited: "editada,editadas,editado,editados",
    seasons: { spring: "primavera", summer: "verano", autumn: "otoño", winter: "invierno" },
    feasts: { christmas: "navidad,navidades,nochebuena", newYear: "año nuevo,nochevieja,fin de año", valentine: "san valentín", halloween: "halloween" },
    relative: {
      today: "hoy", yesterday: "ayer", beforeYesterday: "anteayer,antes de ayer",
      thisWeek: "esta semana", lastWeek: "semana pasada,pasada semana", last7Days: "última semana,últimos 7 días",
      thisMonth: "este mes", lastMonth: "mes pasado,pasado mes", thisYear: "este año", lastYear: "año pasado,pasado año",
    },
    stopwords: "a al con de del e el en la las lo los o para por sobre un una unas unos y",
  },
  fr: {
    types: {
      favorites: "favori,favorite,favorites,préféré,préférés,préférée,préférées",
      videos: "vidéo,film,films",
      selfies: "selfie,autoportrait,autoportraits",
      screenshots: "capture d'écran,captures d'écran,capture,captures,screenshot",
      panoramas: "panorama,panoramique,panoramiques",
      portraits: "portrait",
      "long-exposure": "pose longue,longue exposition",
      timelapse: "timelapse,time lapse",
      "slow-motion": "ralenti,slow motion",
      cinematic: "cinématique,cinéma",
      bursts: "rafale",
      "screen-recordings": "enregistrement d'écran,enregistrement de l'écran,enregistrements de l'écran",
      "dual-camera": "double capture,doubles captures",
    },
    photo: "photo,photos,photographie,photographies,image,images",
    edited: "modifiée,modifiées,modifié,modifiés,retouchée,retouchées",
    seasons: { spring: "printemps", summer: "été", autumn: "automne", winter: "hiver" },
    feasts: { christmas: "noël", newYear: "nouvel an,jour de l'an,réveillon", valentine: "saint valentin", halloween: "halloween" },
    relative: {
      today: "aujourd'hui", yesterday: "hier", beforeYesterday: "avant hier",
      thisWeek: "cette semaine", lastWeek: "semaine dernière,semaine passée", last7Days: "dernière semaine,7 derniers jours",
      thisMonth: "ce mois,ce mois ci", lastMonth: "mois dernier,mois passé", thisYear: "cette année", lastYear: "année dernière,an dernier,année passée",
    },
    stopwords: "a à au aux avec chez dans de des du en et la le les l d par pour sur un une",
    elision: /^(?:l|d|j|n|s|qu)['’](?=.)/i,
  },
  de: {
    types: {
      favorites: "favorit,lieblingsfoto,lieblingsfotos",
      videos: "video,film,filme",
      selfies: "selfie",
      screenshots: "bildschirmfoto,screenshot",
      panoramas: "panorama",
      portraits: "portrait,portraits,porträt",
      "long-exposure": "langzeitbelichtungen",
      timelapse: "timelapse,zeitraffer",
      "slow-motion": "slow motion,slowmo",
      cinematic: "kino,kinomodus",
      bursts: "serie,serienbild,serienbilder,serienaufnahme",
      "screen-recordings": "bildschirmaufnahme,bildschirmvideo,bildschirmvideos",
      "dual-camera": "doppelaufnahmen",
    },
    photo: "foto,fotos,bild,bilder,aufnahme,aufnahmen",
    edited: "bearbeitet,bearbeitete,bearbeiteten",
    seasons: { spring: "frühling,frühjahr", summer: "sommer", autumn: "herbst", winter: "winter" },
    feasts: { christmas: "weihnachten,heiligabend", newYear: "silvester,neujahr", valentine: "valentinstag", halloween: "halloween" },
    relative: {
      today: "heute", yesterday: "gestern", beforeYesterday: "vorgestern",
      thisWeek: "diese woche,dieser woche", lastWeek: "letzte woche,letzter woche,vorige woche", last7Days: "letzte 7 tage,letzten 7 tage",
      thisMonth: "diesen monat,dieser monat,diesem monat", lastMonth: "letzter monat,letzten monat,vorigen monat",
      thisYear: "dieses jahr,diesem jahr", lastYear: "letztes jahr,letzten jahr,letztem jahr,voriges jahr",
    },
    stopwords: "am an auf aus bei das dem den der des die ein eine einem einen einer für im in ins mit nach und um vom von zu zum zur",
  },
  pt: {
    types: {
      favorites: "favorito,favorita,favoritas",
      videos: "vídeo,filme,filmes",
      selfies: "selfie",
      screenshots: "captura de tela,captura,capturas,captura de ecrã,capturas de ecrã,screenshot",
      panoramas: "panorâmica,panorama,panoramas",
      portraits: "retrato",
      "long-exposure": "longas exposições",
      timelapse: "timelapse,lapso de tempo",
      "slow-motion": "câmara lenta,slow motion",
      cinematic: "cinema,cinematográfico,cinematográficos",
      bursts: "sequência,rajada,rajadas",
      "screen-recordings": "gravação de tela,gravação,gravações,gravações de ecrã,gravação de ecrã",
      "dual-camera": "capturas duplas",
    },
    photo: "foto,fotos,fotografia,fotografias",
    edited: "editada,editadas,editado,editados",
    seasons: { spring: "primavera", summer: "verão", autumn: "outono", winter: "inverno" },
    feasts: { christmas: "natal", newYear: "ano novo,réveillon,passagem de ano", valentine: "dia de são valentim,são valentim", halloween: "halloween,dia das bruxas" },
    relative: {
      today: "hoje", yesterday: "ontem", beforeYesterday: "anteontem",
      thisWeek: "esta semana,essa semana,nesta semana", lastWeek: "semana passada", last7Days: "última semana,últimos 7 dias",
      thisMonth: "este mês,esse mês,neste mês", lastMonth: "mês passado", thisYear: "este ano,esse ano,neste ano", lastYear: "ano passado",
    },
    stopwords: "a ao aos as às com da das de do dos e em na nas no nos o os ou para pela pelo por sobre um uma",
  },
};

export const words = WORDS[language];
export const list = (s: string | undefined) => (s ? s.split(",") : []);
