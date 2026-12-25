"use strict";

// Garde les connexions WebRTC ouvertes par LiveKit, pour lire le chemin choisi.
const connexions = [];
const Origine = window.RTCPeerConnection;
window.RTCPeerConnection = class extends Origine {
  constructor(...options) {
    super(...options);
    connexions.push(this);
  }
};

const element = (id) => document.getElementById(id);
const attendre = (ms) => new Promise((suite) => setTimeout(suite, ms));

function dire(texte) {
  const ligne = document.createElement("li");
  ligne.textContent = texte;
  element("resultats").append(ligne);
}

async function cheminChoisi() {
  for (const connexion of connexions) {
    if (connexion.connectionState !== "connected") continue;
    const mesures = await connexion.getStats();
    let paire;
    for (const m of mesures.values()) {
      // Chrome désigne la paire dans « transport », Firefox la marque « selected ».
      if (m.type === "transport" && m.selectedCandidatePairId) {
        paire = mesures.get(m.selectedCandidatePairId);
      } else if (m.type === "candidate-pair" && m.selected) {
        paire = m;
      }
    }
    const nas = paire && mesures.get(paire.remoteCandidateId);
    if (nas) return { protocole: nas.protocol.toLowerCase(), adresse: nas.address, port: nas.port };
  }
  return null;
}

async function attendreChemin(protocole) {
  for (let essai = 0; essai < 40; essai++) {
    const chemin = await cheminChoisi();
    if (chemin && (!protocole || chemin.protocole === protocole)) return chemin;
    await attendre(500);
  }
  return null;
}

async function diagnostiquer() {
  if (!window.LivekitClient) return dire("cdn.jsdelivr.net est bloqué : impossible de tester ici.");
  const reponse = await fetch("/api/v1/salons/1/vocal", {
    method: "POST",
    headers: { Authorization: `Bearer ${element("code").value}` },
  });
  const acces = await reponse.json();
  if (!reponse.ok) return dire(acces.message);
  dire("API : joignable, jeton reçu.");

  const salon = new LivekitClient.Room();
  try {
    await salon.connect(acces.url, acces.jeton);
  } catch (erreur) {
    dire(`Connexion impossible : ${erreur.message}`);
    // LiveKit distingue ainsi l'échec du média de celui de la signalisation.
    return dire(erreur.message.includes("pc connection")
      ? "7882/udp et 7881/tcp ne passent ni l'un ni l'autre : redirection de la box, ou CGNAT."
      : "La voix n'est pas joignable : nom de domaine, tunnel ou Caddy.");
  }
  try {
    const chemin = await attendreChemin();
    if (!chemin) return dire("Connecté, mais le navigateur ne donne pas le chemin choisi.");
    const detail = `${chemin.adresse}:${chemin.port}`;
    if (chemin.protocole === "udp") dire(`UDP : passe, vers ${detail}. C'est le bon résultat.`);
    else dire(`UDP : bloqué. La connexion passe en TCP de secours, vers ${detail}.`);

    await salon.simulateScenario("force-tcp");
    const secours = await attendreChemin("tcp");
    if (secours) dire(`TCP de secours : passe, vers ${secours.adresse}:${secours.port}.`);
    else dire("TCP de secours : ne passe pas. Vérifier la redirection 7881/tcp.");
  } finally {
    await salon.disconnect();
  }
}

element("formulaire").addEventListener("submit", async (evenement) => {
  evenement.preventDefault();
  element("lancer").disabled = true;
  element("resultats").replaceChildren();
  connexions.length = 0;
  try {
    await diagnostiquer();
  } catch (erreur) {
    dire(`Erreur : ${erreur.message}`);
  }
  dire("Terminé.");
  element("lancer").disabled = false;
});
