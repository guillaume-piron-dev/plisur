// Présentation de Plisur, logiciel libre (PowerPoint), générée : node deck.js
// Palette « Nuit de Plisur » (marque/lisez_moi.md). Titres Arial, texte Calibri : présentes sur tout poste Office.
const pptxgen = require("pptxgenjs");
const fs = require("fs");
const path = require("path");
const React = require("react");
const ReactDOMServer = require("react-dom/server");
const sharp = require("sharp");
const Fi = require("react-icons/fi");
const { applyTheme } = require("/mnt/skills/public/pptx/scripts/apply_theme.js");

const ICI = __dirname;
const SORTIE = process.argv[2] || path.join(ICI, "..", "plisur_presentation.pptx");
// La vidéo de 40 s, insérée en diapositive 2 : celle donnée, sinon communication/plisur_video_40s.mp4 si elle existe.
const VIDEO_PAR_DEFAUT = path.join(ICI, "..", "plisur_video_40s.mp4");
const VIDEO = process.argv[3] || (fs.existsSync(VIDEO_PAR_DEFAUT) ? VIDEO_PAR_DEFAUT : undefined);

const THEME = {
  name: "Nuit de Plisur",
  headFontFace: "Arial",
  bodyFontFace: "Calibri",
  colors: {
    dk1: "1E1538", lt1: "FFFFFF", dk2: "43297A", lt2: "F4F0FA",
    accent1: "8E6CC9", accent2: "D06C8A", accent3: "78C2B1", accent4: "F2C46D", accent5: "E991B8", accent6: "FFF4D6",
    hlink: "43297A", folHlink: "8E6CC9",
  },
};
const HEX = THEME.colors;
const MUET = "5B5272";
const MUET_SOMBRE = "B9B0CC";

const pres = new pptxgen();
pres.layout = "LAYOUT_WIDE"; // 13,333 x 7,5 pouces
pres.author = "Guillaume Piron";
pres.title = "Plisur : présentation";
pres.theme = { headFontFace: THEME.headFontFace, bodyFontFace: THEME.bodyFontFace };
const C = pres.SchemeColor;
// Liste fermée des images de la présentation : aucun chemin ne vient de l'extérieur.
const IMAGES = {
  "plisur_symbole_1024.png": path.join(ICI, "plisur_symbole_1024.png"),
  // Le pied des diapositives montre le symbole à 0,32 pouce : en dessous de 48 px, la version favicon (marque/lisez_moi.md).
  "plisur_favicon_64.png": path.join(ICI, "..", "..", "marque", "png", "plisur_favicon_64.png"),
  "heros_carre.png": path.join(ICI, "heros_carre.png"),
  "affiche_video.png": path.join(ICI, "affiche_video.png"),
  "FichePartenaire.png": path.join(ICI, "FichePartenaire.png"),
  "ClientWindowsReel.png": path.join(ICI, "ClientWindowsReel.png"),
  "terminal_banc.png": path.join(ICI, "terminal_banc.png"),
};
// Largeur et hauteur d'une image PNG, lues dans son en-tête (IHDR).
const taillePng = (f) => { const b = fs.readFileSync(f); return [b.readUInt32BE(16), b.readUInt32BE(20)]; };
const img = (f) => {
  if (!Object.prototype.hasOwnProperty.call(IMAGES, f)) throw new Error("image inconnue : " + f);
  return IMAGES[f];
};

async function icone(nom, couleur, taille = 256) {
  const svg = ReactDOMServer.renderToStaticMarkup(React.createElement(Fi[nom], { color: "#" + couleur, size: taille }));
  const buf = await sharp(Buffer.from(svg)).png().toBuffer();
  return "image/png;base64," + buf.toString("base64");
}

// ------------------------------------------------------------------ dispositions
const TITRE = { x: 0.7, y: 0.5, w: 11.9, h: 0.95, fontSize: 32, bold: true, valign: "top", align: "left", margin: 0 };
pres.defineSlideMaster({
  title: "CLAIR",
  background: { color: HEX.lt1 },
  objects: [
    { placeholder: { options: { name: "titre", type: "title", ...TITRE, color: C.text1, fontFace: THEME.headFontFace }, text: "" } },
    { image: { path: img("plisur_favicon_64.png"), x: 0.7, y: 6.93, w: 0.32, h: 0.32 } },
    { text: { text: "Plisur · logiciel libre (AGPL)", options: { x: 1.1, y: 6.93, w: 4, h: 0.32, fontSize: 12, color: MUET, margin: 0, valign: "middle" } } },
  ],
  slideNumber: { x: 12.1, y: 6.93, w: 0.53, h: 0.32, fontSize: 12, color: MUET, align: "right" },
});
pres.defineSlideMaster({
  title: "SOMBRE",
  background: { color: HEX.dk1 },
  objects: [
    { placeholder: { options: { name: "titre", type: "title", ...TITRE, color: C.background1, fontFace: THEME.headFontFace }, text: "" } },
    { image: { path: img("plisur_favicon_64.png"), x: 0.7, y: 6.93, w: 0.32, h: 0.32 } },
    { text: { text: "Plisur · logiciel libre (AGPL)", options: { x: 1.1, y: 6.93, w: 4, h: 0.32, fontSize: 12, color: MUET_SOMBRE, margin: 0, valign: "middle" } } },
  ],
  slideNumber: { x: 12.1, y: 6.93, w: 0.53, h: 0.32, fontSize: 12, color: MUET_SOMBRE, align: "right" },
});
pres.defineSlideMaster({ title: "COUVERTURE", background: { color: HEX.dk1 }, objects: [] });

function texte(s, t, o) {
  s.addText(t, { isTextBox: true, margin: 0, fontFace: THEME.bodyFontFace, ...o });
}
function medaillon(s, f, x, y, d, nom) {
  // Le motif de la présentation : le médaillon du gardien (série « Gardien », communication/gardien/), filet d'or.
  s.addShape(pres.shapes.OVAL, { x: x - 0.06, y: y - 0.06, w: d + 0.12, h: d + 0.12, fill: { color: HEX.dk1 }, line: { color: HEX.accent4, width: 1 }, objectName: nom + "_cadre" });
  s.addImage({ path: img(f), x, y, w: d, h: d, rounding: true, objectName: nom, altText: "Le gardien de Plisur : une silhouette encapuchonnée dans une serrure de lumière, sous la lune" });
}
async function pastille(s, nomIcone, x, y, d, fond, encre) {
  s.addShape(pres.shapes.OVAL, { x, y, w: d, h: d, fill: { color: fond }, line: { color: fond, width: 0 } });
  const m = d * 0.26;
  s.addImage({ data: await icone(nomIcone, encre), x: x + m, y: y + m, w: d - 2 * m, h: d - 2 * m });
}
function carte(s, x, y, w, h, sombre = false) {
  s.addShape(pres.shapes.ROUNDED_RECTANGLE, {
    x, y, w, h, rectRadius: 0.12, fill: { color: sombre ? HEX.dk2 : HEX.lt2 }, line: { color: sombre ? HEX.dk2 : HEX.lt2, width: 0 },
  });
}
function etiquette(s, t, x, y, w, sombre = false) {
  s.addShape(pres.shapes.ROUNDED_RECTANGLE, { x, y, w, h: 0.34, rectRadius: 0.17, fill: { color: sombre ? HEX.dk2 : "FCEFF4" }, line: { color: C.accent2, width: 1 } });
  texte(s, t, { x, y, w, h: 0.34, fontSize: 12, bold: true, color: sombre ? C.accent5 : C.accent2, align: "center", valign: "middle" });
}

async function construire() {
  // 1 ---------------------------------------------------------------- couverture
  pres.addSection({ title: "Ouverture" });
  let s = pres.addSlide({ masterName: "COUVERTURE", sectionTitle: "Ouverture" });
  medaillon(s, "heros_carre.png", 7.75, 1.05, 4.9, "heros");
  texte(s, "Plisur", { x: 0.8, y: 1.55, w: 6.4, h: 1.2, fontSize: 66, bold: true, color: C.accent6, fontFace: THEME.headFontFace });
  texte(s, "Le serveur SFTP qui ne garde rien en clair", { x: 0.8, y: 2.85, w: 6.4, h: 1.0, fontSize: 26, color: C.accent5 });
  texte(s, "Vos partenaires déposent. Seul le destinataire peut lire : piraté, le serveur ne livre rien de déjà déposé.", { x: 0.8, y: 4.0, w: 6.2, h: 1.0, fontSize: 18, color: C.background1 });
  texte(s, "Présentation · logiciel libre · décembre 2026", { x: 0.8, y: 6.55, w: 7, h: 0.4, fontSize: 12, color: MUET_SOMBRE });
  s.addNotes(
    "Bonjour. En vingt minutes : vos échanges de fichiers avec vos partenaires, ce qui leur arrive quand le serveur qui les reçoit est piraté, et Plisur, un logiciel libre que je prépare. Ensuite, vos questions.\n\n" +
    "Plisur tient en une phrase : vos partenaires déposent, seul le destinataire peut lire. Si le serveur est piraté, il ne livre aucun des fichiers déjà déposés : il n'a pas la clé."
  );

  // 2 ---------------------------------------------------------------- la vidéo
  if (VIDEO && fs.existsSync(VIDEO)) {
    s = pres.addSlide({ masterName: "SOMBRE", sectionTitle: "Ouverture" });
    s.addText("Plisur en 40 secondes", { placeholder: "titre" });
    s.addMedia({ type: "video", path: VIDEO, cover: "data:image/png;base64," + fs.readFileSync(img("affiche_video.png")).toString("base64"), x: 1.87, y: 1.4, w: 9.6, h: 5.4, objectName: "video" });
    s.addNotes("Quarante secondes pour l'idée, en images. Lancer la vidéo et ne rien dire pendant qu'elle passe. Ensuite : « Voyons maintenant d'où vient le problème. »");
  }

  // 3 ---------------------------------------------------------------- le contexte
  pres.addSection({ title: "Le problème" });
  s = pres.addSlide({ masterName: "CLAIR", sectionTitle: "Le problème" });
  s.addText("Vos fichiers entrent chaque jour par la même porte", { placeholder: "titre" });
  texte(s, [
    { text: "Factures de fournisseurs, relevés de livraison, commandes, plans : vos partenaires vous les déposent par SFTP ou par un vieux serveur FTP, souvent avec des scripts.", options: { breakLine: true, paraSpaceAfter: 12 } },
    { text: "Ce serveur est ouvert sur Internet jour et nuit.", options: { bold: true, breakLine: true, paraSpaceAfter: 12 } },
    { text: "Et il garde vos fichiers, souvent lisibles par quiconque y entre.", options: {} },
  ], { x: 0.7, y: 1.75, w: 4.9, h: 3.8, fontSize: 18, color: C.text1, valign: "top" });
  // la constellation : vos partenaires reliés au serveur
  const partenaires = [["Atelier", 7.25, 1.65], ["Transporteur", 6.6, 2.7], ["Cabinet", 6.35, 3.75], ["Fournisseur", 6.6, 4.8], ["Client", 7.25, 5.85]];
  const D = 0.55, srv = { x: 9.0, y: 3.45, w: 1.65, h: 1.2 };
  const ax = srv.x, ay = srv.y + srv.h / 2;
  for (const [, x, y] of partenaires) {
    const x1 = x + D / 2, y1 = y + D / 2;
    s.addShape(pres.shapes.LINE, { x: x1, y: Math.min(y1, ay), w: ax - x1, h: Math.max(Math.abs(ay - y1), 0.001), flipV: ay < y1,
      line: { color: C.accent1, width: 1.5, dashType: "dash" } });
  }
  for (const [n, x, y] of partenaires) {
    await pastille(s, "FiUser", x, y, D, HEX.lt2, HEX.dk2);
    texte(s, n, { x: x - 0.6, y: y + D + 0.02, w: D + 1.2, h: 0.26, fontSize: 12, color: MUET, align: "center" });
  }
  carte(s, srv.x, srv.y, srv.w, srv.h);
  s.addImage({ data: await icone("FiServer", HEX.dk2), x: srv.x + 0.6, y: srv.y + 0.15, w: 0.45, h: 0.45 });
  texte(s, "Votre serveur de transfert", { x: srv.x + 0.05, y: srv.y + 0.65, w: srv.w - 0.1, h: 0.48, fontSize: 12, bold: true, color: C.text1, align: "center" });
  s.addShape(pres.shapes.LINE, { x: srv.x + srv.w, y: ay, w: 0.75, h: 0, line: { color: C.text2, width: 2, endArrowType: "triangle" } });
  await pastille(s, "FiBriefcase", 11.5, ay - 0.35, 0.7, HEX.dk2, HEX.accent6);
  texte(s, "Vous", { x: 11.15, y: ay + 0.4, w: 1.4, h: 0.3, fontSize: 12, bold: true, color: C.text1, align: "center" });
  s.addNotes(
    "Chez vous, chaque jour, des fichiers arrivent de l'extérieur : factures de fournisseurs, relevés de livraison, commandes, plans. Ils arrivent souvent par SFTP, parfois encore par un vieux serveur FTP, déposés par des personnes ou par des scripts.\n\n" +
    "Ce serveur est la porte d'entrée : ouvert sur Internet jour et nuit, et il garde ces fichiers.\n\n" +
    "Question à poser : « Combien de partenaires vous déposent des fichiers, et où ces fichiers restent-ils ensuite ? »"
  );

  // 4 ---------------------------------------------------------------- les attaques
  s = pres.addSlide({ masterName: "SOMBRE", sectionTitle: "Le problème" });
  s.addText("Serveur piraté, fichiers lisibles", { placeholder: "titre" });
  const attaques = [
    ["2023", "MOVEit Transfer", "CVE-2023-34362"],
    ["2023", "GoAnywhere MFT", "CVE-2023-0669"],
    ["2024", "Cleo Harmony, VLTrader, LexiCom", "CVE-2024-50623"],
    ["2024-2025", "CrushFTP", "CVE-2024-4040, CVE-2025-31161"],
  ];
  s.addShape(pres.shapes.LINE, { x: 1.2, y: 2.62, w: 10.9, h: 0, line: { color: C.accent1, width: 2 } });
  attaques.forEach(([an, nom, cve], i) => {
    const x = 0.75 + i * 3.0;
    s.addShape(pres.shapes.OVAL, { x: x + 0.3, y: 2.37, w: 0.5, h: 0.5, fill: { color: C.accent2 }, line: { color: C.accent5, width: 2 } });
    texte(s, an, { x, y: 1.72, w: 2.7, h: 0.5, fontSize: 22, bold: true, color: C.accent4, fontFace: THEME.headFontFace });
    texte(s, nom, { x, y: 3.1, w: 2.7, h: 0.75, fontSize: 18, bold: true, color: C.background1, valign: "top" });
    texte(s, cve, { x, y: 3.85, w: 2.7, h: 0.5, fontSize: 12, color: MUET_SOMBRE, valign: "top" });
  });
  carte(s, 0.7, 4.75, 11.9, 1.6, true);
  texte(s, [
    { text: "À chaque fois, l'attaquant est passé par une faille du logiciel, pas par le chiffrement. ", options: { color: C.background1 } },
    { text: "Le serveur pouvait lire les fichiers qu'il gardait : ils ont été volés.", options: { bold: true, color: C.accent6 } },
  ], { x: 1.05, y: 4.9, w: 11.2, h: 1.3, fontSize: 20, valign: "middle" });
  s.addNotes(
    "Depuis 2023, quatre logiciels de transfert très répandus ont été attaqués à grande échelle : MOVEit Transfer en 2023, GoAnywhere la même année, la gamme Cleo fin 2024, CrushFTP en 2024 et 2025. Les références CVE sont à l'écran : ce sont des faits publics.\n\n" +
    "Le point commun : l'attaquant n'a pas cassé le chiffrement. Il est entré par une faille du logiciel, et le serveur pouvait lire les fichiers qu'il gardait, même chiffrés sur son disque, puisqu'il en avait la clé. Des centaines d'organisations ont vu leurs fichiers lus et volés.\n\n" +
    "[Ne pas dénigrer ces éditeurs : tout logiciel peut avoir une faille. La vraie question est ce qu'une faille permet de prendre.]"
  );

  // 5 ---------------------------------------------------------------- pourquoi maintenant
  s = pres.addSlide({ masterName: "CLAIR", sectionTitle: "Le problème" });
  s.addText("Pourquoi en parler maintenant", { placeholder: "titre" });
  const raisons = [
    ["Déc. 2026", "La loi Résilience transpose NIS 2", "Adoptée le 15 décembre : 15\u00A0000 à 18\u00A0000 entités françaises concernées, et leurs fournisseurs par ricochet. Les échanges de fichiers font partie de la chaîne à sécuriser.", "FiFileText"],
    ["4", "logiciels de transfert très répandus piratés depuis 2023", "La faille d'un seul logiciel a suffi à exposer les fichiers de centaines d'organisations.", "FiAlertTriangle"],
    ["2030", "Post-quantique : l'horizon fixé par l'ANSSI", "Exigé pour qualifier les produits critiques dès 2027 ; plus de nouveau déploiement sans lui après 2030.", "FiCpu"],
  ];
  for (let i = 0; i < 3; i++) {
    const [chiffre, titre, detail, ic] = raisons[i];
    const x = 0.7 + i * 4.05;
    carte(s, x, 1.75, 3.75, 4.3);
    await pastille(s, ic, x + 0.35, 2.05, 0.62, HEX.dk2, HEX.accent6);
    texte(s, chiffre, { x: x + 0.35, y: 2.85, w: 3.1, h: 0.85, fontSize: 36, bold: true, color: C.text2, fontFace: THEME.headFontFace });
    texte(s, titre, { x: x + 0.35, y: 3.72, w: 3.1, h: 0.75, fontSize: 16, bold: true, color: C.text1, valign: "top" });
    texte(s, detail, { x: x + 0.35, y: 4.5, w: 3.1, h: 1.45, fontSize: 14, color: MUET, valign: "top" });
  }
  texte(s, "Nous ne disons jamais « conforme NIS 2 » : Plisur vous aide à répondre aux objectifs de sécurité de NIS 2 sur un point précis, les échanges de fichiers.", { x: 0.7, y: 6.22, w: 11.9, h: 0.5, fontSize: 13, italic: true, color: MUET });
  s.addNotes(
    "Trois raisons d'en parler maintenant.\n\n" +
    "Un : la loi Résilience, adoptée le 15 décembre, transpose NIS 2 en droit français. Quinze à dix-huit mille entités sont concernées, et leurs fournisseurs par ricochet. Les échanges de fichiers avec les partenaires font partie de la chaîne d'approvisionnement à sécuriser.\n\n" +
    "Deux : les attaques de la diapositive précédente. Une seule faille a suffi chaque fois.\n\n" +
    "Trois : le post-quantique. L'ANSSI prévoit de l'exiger pour qualifier les produits critiques dès 2027 et recommande de ne plus déployer de produit sans lui après 2030. Les fichiers volés aujourd'hui pourront être déchiffrés demain : c'est maintenant qu'il faut les protéger.\n\n" +
    "Et une règle : nous ne dirons jamais qu'un logiciel rend conforme. Plisur aide sur un point précis."
  );

  // 6 ---------------------------------------------------------------- la solution
  pres.addSection({ title: "Plisur" });
  s = pres.addSlide({ masterName: "CLAIR", sectionTitle: "Plisur" });
  s.addText("Seul le destinataire peut lire", { placeholder: "titre" });
  const etapes = [
    ["1", "Le déposant", "Dépose avec un client SFTP à jour : WinSCP, OpenSSH, lftp, un script ou son ERP.", "Échange de clés ML-KEM (post-quantique)", "FiUploadCloud"],
    ["2", "Le serveur Plisur", "Chiffre le fichier au fil de l'eau, dès son arrivée. Ne garde aucune clé de déchiffrement. Signe l'accusé de réception.", "Le clair ne touche jamais le disque", "FiServer"],
    ["3", "Le destinataire", "Déchiffre sur son poste, avec une clé qui ne quitte jamais ce poste.", "Seul lui peut lire", "FiKey"],
  ];
  for (let i = 0; i < 3; i++) {
    const [n, titre, detail, preuve, ic] = etapes[i];
    const x = 0.7 + i * 4.1, sombre = i === 1;
    carte(s, x, 1.75, 3.6, 3.75, sombre);
    await pastille(s, ic, x + 0.3, 2.05, 0.7, sombre ? HEX.accent4 : HEX.dk2, sombre ? HEX.dk1 : HEX.accent6);
    texte(s, n, { x: x + 2.7, y: 2.0, w: 0.6, h: 0.7, fontSize: 32, bold: true, color: sombre ? C.accent5 : C.accent1, align: "right", fontFace: THEME.headFontFace });
    texte(s, titre, { x: x + 0.3, y: 2.95, w: 3.0, h: 0.5, fontSize: 20, bold: true, color: sombre ? C.background1 : C.text1 });
    texte(s, detail, { x: x + 0.3, y: 3.5, w: 3.0, h: 1.45, fontSize: 14, color: sombre ? HEX.lt2 : MUET, valign: "top" });
    texte(s, preuve, { x: x + 0.3, y: 4.95, w: 3.0, h: 0.4, fontSize: 12, bold: true, color: sombre ? C.accent4 : C.text2 });
    if (i < 2) s.addShape(pres.shapes.LINE, { x: x + 3.65, y: 3.62, w: 0.4, h: 0, line: { color: C.accent1, width: 2.5, endArrowType: "triangle" } });
  }
  carte(s, 0.7, 5.75, 11.9, 0.85);
  s.addImage({ data: await icone("FiShield", HEX.accent2), x: 1.0, y: 5.95, w: 0.45, h: 0.45 });
  texte(s, "Piraté, le serveur ne livre aucun fichier déjà déposé : il n'a pas la clé.", { x: 1.65, y: 5.8, w: 10.7, h: 0.75, fontSize: 20, bold: true, color: C.text1, valign: "middle" });
  s.addNotes(
    "Voici l'idée, en trois temps.\n\n" +
    "Un : votre partenaire dépose comme aujourd'hui, avec WinSCP, OpenSSH, un script ou son ERP, pourvu que l'outil soit à jour. La connexion utilise déjà un échange de clés post-quantique, ML-KEM.\n\n" +
    "Deux : le serveur Plisur chiffre le fichier pendant qu'il arrive, pour le destinataire. Le clair ne touche jamais le disque. Et le serveur ne garde aucune clé de déchiffrement.\n\n" +
    "Trois : le destinataire, chez vous, déchiffre sur son poste, avec une clé qui ne quitte jamais ce poste.\n\n" +
    "Conséquence : si un jour le serveur est piraté, l'attaquant trouve des fichiers qu'il ne peut pas lire. Il peut gêner, pas lire ce qui est déjà déposé ; seuls les dépôts simples qui arrivent pendant qu'il tient le serveur passent en clair devant lui, le temps d'être chiffrés. Avec le client Plisur, même pas. C'est toute la différence avec les attaques de tout à l'heure."
  );

  // 7 ---------------------------------------------------------------- vos partenaires
  s = pres.addSlide({ masterName: "CLAIR", sectionTitle: "Plisur" });
  s.addText("Rien ne change pour vos partenaires", { placeholder: "titre" });
  s.addImage({ path: img("FichePartenaire.png"), x: 0.75, y: 1.6, w: 3.6, h: 3.6 * 1123 / 794, objectName: "fiche_partenaire", altText: "Fiche remise au partenaire" });
  s.addShape(pres.shapes.RECTANGLE, { x: 0.75, y: 1.6, w: 3.6, h: 3.6 * 1123 / 794, fill: { type: "none" }, line: { color: HEX.lt2, width: 1 } });
  const pts = [
    ["FiTool", "Leurs outils habituels", "WinSCP 6.5+, OpenSSH récent, lftp, rclone récent, scripts : tout client SFTP à jour (liste mesurée)."],
    ["FiKey", "Une clé SSH par partenaire", "Pas de mot de passe à voler ni à deviner ; une clé révoquée l'est tout de suite."],
    ["FiFolder", "Un dossier par destinataire", "Le partenaire voit seulement /envoyer/comptabilite et ses accusés ; rien d'autre sur le serveur."],
    ["FiFileText", "Une fiche d'une page", "Adresse, empreinte du serveur, dossiers : tout ce qu'il faut pour se connecter le premier jour."],
  ];
  for (let i = 0; i < pts.length; i++) {
    const [ic, titre, detail] = pts[i];
    const y = 1.65 + i * 1.22;
    await pastille(s, ic, 5.0, y, 0.62, HEX.lt2, HEX.dk2);
    texte(s, titre, { x: 5.85, y: y - 0.02, w: 6.7, h: 0.4, fontSize: 18, bold: true, color: C.text1 });
    texte(s, detail, { x: 5.85, y: y + 0.4, w: 6.7, h: 0.7, fontSize: 14, color: MUET, valign: "top" });
  }
  s.addNotes(
    "Le point qui rassure le plus : la plupart de vos partenaires ne changent rien. Plisur parle le SFTP standard, celui d'OpenSSH. WinSCP récent, OpenSSH récent, lftp et les scripts qui s'appuient dessus marchent tels quels : chaque client a été essayé sur un vrai serveur Plisur. Ceux qui ont un outil trop ancien, sans échange de clés post-quantique, le mettent à jour ; la liste mesurée est fournie." +
    "Chaque partenaire a sa clé SSH, pas de mot de passe. Il ne voit qu'un dossier par destinataire autorisé et ses accusés de réception.\n\n" +
    "Et il reçoit cette fiche d'une page : l'adresse, l'empreinte du serveur à vérifier, les dossiers. C'est tout ce qu'il faut pour le premier dépôt."
  );

  // 8 ---------------------------------------------------------------- de votre côté
  s = pres.addSlide({ masterName: "CLAIR", sectionTitle: "Plisur" });
  s.addText("De votre côté : les fichiers reçus, et la preuve", { placeholder: "titre" });
  // La vraie capture (Windows Sandbox, 24/12, interface en 16 px, six onglets), pas la maquette, recadrée sur l'onglet Reçus et posée
  // presque à sa taille d'écran : sur un écran de 1920 px, 7,7 pouces font 1 100 px, son texte garde ses 16 px.
  const [lc, hc] = taillePng(img("ClientWindowsReel.png"));
  const lw = 7.7, lh = lw * hc / lc;
  s.addImage({ path: img("ClientWindowsReel.png"), x: 0.75, y: 1.6, w: lw, h: lh, objectName: "client_windows", altText: "Le vrai client Plisur sous Windows, onglet Reçus : une facture déposée par un partenaire, ouverte et vérifiée" });
  s.addShape(pres.shapes.RECTANGLE, { x: 0.75, y: 1.6, w: lw, h: lh, fill: { type: "none" }, line: { color: "DCD5E6", width: 1 } });
  etiquette(s, "Le vrai client, Windows 11 neuf", 0.75 + lw - 3.1, 1.6 + lh + 0.2, 3.1); // sous la capture : rien n'en est caché
  const cotes = [
    ["FiInbox", "Fichiers reçus", "Déchiffrés sur ce poste seulement, à l'ouverture."],
    ["FiCheckCircle", "Accusés de réception signés", "Datés, signés par le serveur, vérifiables à tout moment : la preuve de ce qui est arrivé, et quand."],
    ["FiUserCheck", "Contacts vérifiés", "Vous savez qui a déposé, avec quelle clé."],
  ];
  for (let i = 0; i < cotes.length; i++) {
    const [ic, titre, detail] = cotes[i];
    const y = 1.65 + i * 1.6;
    await pastille(s, ic, 8.85, y, 0.62, HEX.lt2, HEX.dk2);
    texte(s, titre, { x: 9.6, y: y - 0.02, w: 3.0, h: 0.65, fontSize: 16, bold: true, color: C.text1, valign: "top" });
    texte(s, detail, { x: 9.6, y: y + 0.62, w: 3.0, h: 0.85, fontSize: 13, color: MUET, valign: "top" });
  }
  s.addNotes(
    "De votre côté, le destinataire, par exemple la comptabilité, a une petite application, pour Windows, Linux ou macOS. Il montre les fichiers reçus ; ils se déchiffrent sur ce poste seulement, au moment de les ouvrir.\n\n" +
    "Chaque remise produit un accusé de réception daté et signé par le serveur. C'est la preuve qu'un fichier précis est arrivé, et quand : utile en cas de litige avec un fournisseur.\n\n" +
    "[L'image est la vraie application, installée à partir du guide sur un Windows 11 neuf : le fichier a été déposé avec WinSCP, sans le client Plisur, d'où la mention « sans signature de l'expéditeur ». Elle a aussi été essayée au clavier seul, sous Windows et sous Linux.]"
  );

  // 9 ---------------------------------------------------------------- la sécurité
  pres.addSection({ title: "Les preuves" });
  s = pres.addSlide({ masterName: "CLAIR", sectionTitle: "Les preuves" });
  s.addText("La sécurité, sans adjectifs", { placeholder: "titre" });
  const faits = [
    [true, "FiLock", "Une seule porte : OpenSSH 10", "Pas de portail web, pas de code maison exposé à Internet."],
    [true, "FiCpu", "Post-quantique de bout en bout", "Connexion ML-KEM, fichiers chiffrés au format age post-quantique."],
    [true, "FiKey", "Aucune clé sur le serveur", "Seul le destinataire peut déchiffrer ; le clair ne touche pas le disque."],
    [true, "FiActivity", "Des milliards d'essais aléatoires", "Fuzzing des lecteurs de paquets, de session et de fichiers reçus : aucun plantage."],
    [true, "FiCheckCircle", "Accusés de réception signés", "Journal chaîné ; deux signatures exigées : ML-DSA-65 et Ed25519."],
    [true, "FiGitBranch", "Code ouvert sous licence AGPL", "Chacun peut le lire, relancer le banc, le modifier et le redistribuer."],
  ];
  for (let i = 0; i < faits.length; i++) {
    const [fait, ic, titre, detail] = faits[i];
    const x = 0.7 + (i % 3) * 4.05, y = 1.7 + Math.floor(i / 3) * 2.3;
    carte(s, x, y, 3.75, 2.05);
    await pastille(s, ic, x + 0.3, y + 0.3, 0.58, fait ? HEX.dk2 : HEX.lt1, fait ? HEX.accent6 : HEX.accent1);
    texte(s, fait ? "Fait, vérifié au banc" : "En cours, phase 1", { x: x + 1.05, y: y + 0.4, w: 2.5, h: 0.35, fontSize: 12, bold: true, color: fait ? "2F7D6B" : "B0476A" });
    texte(s, titre, { x: x + 0.3, y: y + 0.98, w: 3.25, h: 0.42, fontSize: 15, bold: true, color: C.text1 });
    texte(s, detail, { x: x + 0.3, y: y + 1.4, w: 3.25, h: 0.6, fontSize: 13, color: MUET, valign: "top" });
  }
  s.addNotes(
    "Pas d'adjectifs, des faits. Et je distingue ce qui est fait de ce qui est en cours.\n\n" +
    "Fait et vérifié au banc : une seule porte, OpenSSH 10, sans portail web ni code maison exposé. Le post-quantique de bout en bout : à la connexion avec ML-KEM, et sur les fichiers, chiffrés pour le destinataire. Aucune clé de déchiffrement sur le serveur. Le fuzzing : des milliards d'essais aléatoires sur les parties qui lisent ce qui vient de l'extérieur, sans un seul plantage. Les accusés de réception, signés deux fois, en classique et en post-quantique. Et le code, ouvert sous licence AGPL : chacun peut le lire et relancer les essais."
  );

  // 10 ---------------------------------------------------------------- vérifiez
  s = pres.addSlide({ masterName: "SOMBRE", sectionTitle: "Les preuves" });
  s.addText("Ne nous croyez pas : vérifiez", { placeholder: "titre" });
  const [lt, ht] = taillePng(img("terminal_banc.png"));
  const tw = 11.9, th = tw * ht / lt;
  s.addImage({ path: img("terminal_banc.png"), x: 0.7, y: 1.55, w: tw, h: th, objectName: "sortie_banc", altText: "Sortie réelle du banc de test : 211 vérifications réussies" });
  texte(s, "Sortie réelle du banc de test, sur le poste de développement, le 24/12/2026 (extrait)", { x: 0.7, y: 1.55 + th + 0.1, w: tw, h: 0.3, fontSize: 12, color: MUET_SOMBRE });
  const preuves = [["1", "vrai client SSH dépose un vrai fichier"], ["0", "occurrence de son contenu sur tout le disque du serveur"], ["211", "vérifications au banc aujourd'hui, rejouées à chaque modification"]];
  preuves.forEach(([n, t], i) => {
    const x = 0.7 + i * 4.05;
    texte(s, n, { x, y: 5.95, w: 1.55, h: 0.85, fontSize: 48, bold: true, color: C.accent4, fontFace: THEME.headFontFace, valign: "middle" });
    texte(s, t, { x: x + 1.6, y: 5.95, w: 2.25, h: 0.85, fontSize: 15, color: C.background1, valign: "middle" });
  });
  s.addNotes(
    "Nous ne vous demandons pas de nous croire. Le banc de test dépose un vrai fichier avec un vrai client OpenSSH 10, puis il cherche son contenu dans tout le système de fichiers du serveur : zéro occurrence. Il vérifie que l'enveloppe est bien post-quantique, qu'il n'y a pas d'enveloppe classique seule, que le nom d'origine n'apparaît nulle part. Le destinataire, lui, retrouve son fichier octet pour octet.\n\n" +
    "Ce que vous voyez à l'écran est la sortie réelle de ce banc, le 24 décembre : deux cent onze vérifications, rejouées à chaque modification du code. Le code est ouvert : vous pouvez le rejouer vous-même, en une commande."
  );

  // 11 ---------------------------------------------------------------- libre
  pres.addSection({ title: "Libre" });
  s = pres.addSlide({ masterName: "CLAIR", sectionTitle: "Libre" });
  s.addText("Libre, et à vous", { placeholder: "titre" });
  const libre = [
    ["FiServer", "Le serveur", "Paquets pour Debian 13, Ubuntu 26.04 et Fedora 43 (signés dès la première version), ou image de conteneur pour tout Linux avec Docker ou Podman."],
    ["FiMonitor", "Le poste du destinataire", "Une application pour Windows, Linux et macOS : elle reçoit, vérifie et ouvre ; la clé naît sur le poste, réseau coupé."],
    ["FiGift", "Rien à payer", "Pas d'édition payante ni de licence à acheter : le code est sous GNU AGPL-3.0."],
  ];
  for (let i = 0; i < libre.length; i++) {
    const [ic, titre, detail] = libre[i];
    const x = 0.7 + i * 4.05;
    carte(s, x, 1.75, 3.75, 3.4);
    await pastille(s, ic, x + 0.35, 2.05, 0.62, HEX.dk2, HEX.accent6);
    texte(s, titre, { x: x + 0.35, y: 2.9, w: 3.1, h: 0.5, fontSize: 18, bold: true, color: C.text1, valign: "top" });
    texte(s, detail, { x: x + 0.35, y: 3.45, w: 3.1, h: 1.6, fontSize: 14, color: MUET, valign: "top" });
  }
  texte(s, "Chaque version sera construite sur GitHub, qui atteste la provenance de chaque fichier, puis signée par son auteur ; sa nomenclature logicielle sera publiée avec elle. Aucune version n'est encore publiée.", { x: 0.7, y: 5.45, w: 11.9, h: 0.9, fontSize: 14, color: C.text1, valign: "top" });
  s.addNotes(
    "Plisur est libre. Le serveur s'installe par un paquet signé, ou par une image de conteneur. Le destinataire a une petite application, pour Windows, Linux ou macOS, et sa clé naît sur son poste, réseau coupé.\n\n" +
    "Il n'y a rien à payer : ni édition payante, ni licence à acheter. Le code est sous licence AGPL.\n\n" +
    "Et vous n'avez pas à me croire sur parole pour ce que vous téléchargez : chaque version est construite sur les serveurs de GitHub, qui atteste d'où vient chaque fichier, puis je la signe ; la liste de tout ce qui la compose est publiée avec elle."
  );

  // 12 ---------------------------------------------------------------- où on en est
  s = pres.addSlide({ masterName: "CLAIR", sectionTitle: "Libre" });
  s.addText("Où en est Plisur", { placeholder: "titre" });
  const jalons = [
    ["Fait", "décembre 2026", ["Serveur, administration, remise, accusés signés", "Enfermement par le noyau (Landlock, seccomp)", "Applications Windows, Linux et macOS", "Paquets, image de conteneur, guides", "211 vérifications au banc"], HEX.accent3],
    ["En cours", "janvier 2027", ["Publication du code et de la première version", "Mise en ligne du site", "Essais d'accessibilité (lecteurs d'écran)"], HEX.accent4],
    ["Pas encore", "dit honnêtement", ["Aucun audit externe : prévu après la publication", "FileZilla non mesuré", "Aucune version publiée : les sources seulement"], HEX.accent2],
  ];
  jalons.forEach(([nom, quand, items, couleur], i) => {
    const x = 0.7 + i * 4.05;
    s.addShape(pres.shapes.OVAL, { x: x + 0.05, y: 1.83, w: 0.44, h: 0.44, fill: { color: couleur }, line: { color: HEX.lt1, width: 3 } });
    texte(s, nom, { x: x + 0.65, y: 1.75, w: 3.1, h: 0.6, fontSize: 20, bold: true, color: C.text1, valign: "middle" });
    texte(s, quand, { x: x + 0.65, y: 2.3, w: 3.1, h: 0.35, fontSize: 12, color: MUET });
    texte(s, items.map((t, k) => ({ text: t, options: { bullet: true, breakLine: k < items.length - 1 } })), { x: x + 0.05, y: 2.85, w: 3.7, h: 2.6, fontSize: 15, color: C.text1, valign: "top", paraSpaceAfter: 10 });
  });
  carte(s, 0.7, 5.6, 11.9, 0.9);
  s.addImage({ data: await icone("FiSearch", HEX.accent2), x: 1.0, y: 5.82, w: 0.45, h: 0.45 });
  texte(s, "Les constats des essais sont publiés, y compris les défauts trouvés et corrigés.", { x: 1.65, y: 5.6, w: 10.7, h: 0.9, fontSize: 18, bold: true, color: C.text1, valign: "middle" });
  s.addNotes(
    "Je vous dois l'état exact du projet.\n\n" +
    "Fait en décembre : le serveur, l'administration, la remise et les accusés signés, l'enfermement de chaque session par le noyau, les applications du destinataire pour Windows, Linux et macOS, les paquets, l'image de conteneur et les guides de l'administrateur et du partenaire. Deux cent onze vérifications au banc, rejouées à chaque modification.\n\n" +
    "En cours : la publication du code et de la première version, la mise en ligne du site et les essais avec les lecteurs d'écran.\n\n" +
    "Et ce qui n'est pas fait, je le dis : aucun audit externe n'a encore eu lieu, il est prévu après la publication ; FileZilla n'est pas mesuré ; aucune version n'est encore publiée, seulement les sources. Les constats des essais sont publiés, défauts compris."
  );

  // 13 ---------------------------------------------------------------- conclusion
  pres.addSection({ title: "Conclusion" });
  s = pres.addSlide({ masterName: "COUVERTURE", sectionTitle: "Conclusion" });
  medaillon(s, "heros_carre.png", 8.35, 1.35, 4.0, "heros_fin");
  texte(s, "Essayez-le, lisez-le, dites ce qui manque", { x: 0.8, y: 0.9, w: 7.0, h: 1.4, fontSize: 36, bold: true, color: C.accent6, fontFace: THEME.headFontFace, valign: "top" });
  texte(s, [
    { text: "Un serveur d'essai en dix minutes : paquet ou conteneur", options: { bullet: true, breakLine: true } },
    { text: "Le banc rejoué chez vous, en une commande", options: { bullet: true, breakLine: true } },
    { text: "Vos retours en ticket public, vos failles en signalement privé", options: { bullet: true } },
  ], { x: 0.8, y: 2.6, w: 6.8, h: 2.0, fontSize: 20, color: C.background1, valign: "top", paraSpaceAfter: 12 });
  texte(s, "Guillaume Piron · Montpellier", { x: 0.8, y: 5.2, w: 6.8, h: 0.5, fontSize: 20, bold: true, color: C.accent5 });
  texte(s, "Le serveur SFTP qui ne garde rien en clair.", { x: 0.8, y: 5.75, w: 6.8, h: 0.45, fontSize: 16, italic: true, color: MUET_SOMBRE });
  s.addNotes(
    "Ce que je vous propose est simple : essayez-le. Un serveur d'essai se monte en dix minutes, avec le paquet ou le conteneur. Relancez le banc chez vous, en une commande, et regardez par vous-même que le clair n'est nulle part sur le disque.\n\n" +
    "Et dites-moi ce qui manque : en ticket public pour les questions et les idées, en signalement privé pour une faille.\n\n" +
    "Merci. Vos questions ?\n\n" +
    "[Pour l'orateur : ajouter l'adresse du site et du dépôt quand le nom et le domaine seront choisis. Réponses aux objections : communication/lisez_moi.md.]"
  );

  await pres.writeFile({ fileName: SORTIE });
  await applyTheme(SORTIE, THEME);
  console.log("écrit", SORTIE);
}
construire().catch((e) => { console.error(e); process.exit(1); });
