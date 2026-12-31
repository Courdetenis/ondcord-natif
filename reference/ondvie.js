/* OndCord : la vie des persos. Se pose par-dessus ondavatar.js sans changer son rendu.
   - ONDVIE.perso(recette)      un perso posable dans une scène partagée, sans son socle
   - ONDVIE.Particules          un seul nuage de points pour tous les effets
   Rien ici ne dépend de la page : c'est la référence à porter en Rust. */
(function () {
const T = window.THREE, O = window.ONDAVATAR, A = O.atelier, PI = Math.PI, sin = Math.sin, cos = Math.cos, abs = Math.abs;
const clamp = (v, a, b) => Math.max(a, Math.min(b, v)), smooth = x => (x = clamp(x, 0, 1), x * x * (3 - 2 * x)), vers = (a, b, k, dt) => a + (b - a) * (1 - Math.exp(-k * dt));

/* ---------- particules : atlas 4 x 4 dessiné au démarrage ---------- */
const FORMES = ['point', 'etoile', 'coeur', 'note', 'zzz', 'bulle', 'flocon', 'eclair', 'petale', 'flamme', 'confetti', 'fumee', 'anneau', 'goutte', 'exclamation', 'rond'];
function atlas() {
  const c = A.canvas(512), g = c.getContext('2d'); g.fillStyle = g.strokeStyle = '#fff'; g.lineCap = g.lineJoin = 'round';
  const D = {
    point() { const a = g.createRadialGradient(0, 0, 0, 0, 0, 54); a.addColorStop(0, '#fff'); a.addColorStop(.25, 'rgba(255,255,255,.9)'); a.addColorStop(.45, 'rgba(255,255,255,.28)'); a.addColorStop(1, 'rgba(255,255,255,0)'); g.fillStyle = a; g.fillRect(-64, -64, 128, 128); },
    etoile() { g.beginPath(); for (let i = 0; i < 8; i++) { const a = i * PI / 4 - PI / 2, r = i % 2 ? 13 : 54; g.lineTo(cos(a) * r, sin(a) * r); } g.closePath(); g.fill(); },
    coeur() { g.beginPath(); g.moveTo(0, 46); g.bezierCurveTo(-78, -8, -40, -62, 0, -24); g.bezierCurveTo(40, -62, 78, -8, 0, 46); g.fill(); },
    note() { g.beginPath(); g.ellipse(-20, 34, 20, 15, -.35, 0, 7); g.fill(); g.lineWidth = 10; g.beginPath(); g.moveTo(-3, 32); g.lineTo(-3, -40); g.quadraticCurveTo(26, -30, 28, 2); g.stroke(); },
    zzz() { g.lineWidth = 15; g.beginPath(); g.moveTo(-30, -34); g.lineTo(30, -34); g.lineTo(-30, 34); g.lineTo(30, 34); g.stroke(); },
    bulle() { g.lineWidth = 7; g.globalAlpha = .85; g.beginPath(); g.arc(0, 0, 46, 0, 7); g.stroke(); g.globalAlpha = .18; g.fill(); g.globalAlpha = 1; g.beginPath(); g.ellipse(-18, -20, 11, 7, -.7, 0, 7); g.fill(); },
    flocon() { g.lineWidth = 8; for (let i = 0; i < 3; i++) { g.save(); g.rotate(i * PI / 3); g.beginPath(); g.moveTo(-46, 0); g.lineTo(46, 0); for (const s of [-1, 1]) { g.moveTo(s * 28, 0); g.lineTo(s * 42, 14); g.moveTo(s * 28, 0); g.lineTo(s * 42, -14); } g.stroke(); g.restore(); } },
    eclair() { g.beginPath(); for (const [x, y] of [[10, -54], [-30, 8], [-4, 8], [-12, 54], [30, -12], [4, -12]]) g.lineTo(x, y); g.closePath(); g.fill(); },
    petale() { g.beginPath(); g.moveTo(0, -46); g.bezierCurveTo(44, -20, 30, 40, 0, 46); g.bezierCurveTo(-30, 40, -44, -20, 0, -46); g.fill(); },
    flamme() { g.beginPath(); g.moveTo(4, -54); g.bezierCurveTo(48, -6, 40, 46, 0, 48); g.bezierCurveTo(-42, 46, -40, 2, -12, -16); g.quadraticCurveTo(-4, -30, 4, -54); g.fill(); },
    confetti() { g.fillRect(-28, -14, 56, 28); },
    fumee() { for (const [x, y, r] of [[-18, 8, 26], [16, 10, 28], [0, -14, 28]]) { g.globalAlpha = .7; g.beginPath(); g.arc(x, y, r, 0, 7); g.fill(); } g.globalAlpha = 1; },
    anneau() { g.lineWidth = 9; g.beginPath(); g.arc(0, 0, 50, 0, 7); g.stroke(); },
    goutte() { g.beginPath(); g.moveTo(0, -48); g.bezierCurveTo(40, 6, 32, 44, 0, 46); g.bezierCurveTo(-32, 44, -40, 6, 0, -48); g.fill(); },
    exclamation() { g.beginPath(); g.moveTo(-14, -52); g.lineTo(14, -52); g.lineTo(8, 14); g.lineTo(-8, 14); g.closePath(); g.fill(); g.beginPath(); g.arc(0, 38, 12, 0, 7); g.fill(); },
    rond() { g.beginPath(); g.arc(0, 0, 44, 0, 7); g.fill(); }
  };
  FORMES.forEach((n, i) => { g.save(); g.beginPath(); g.rect(i % 4 * 128, (i / 4 | 0) * 128, 128, 128); g.clip(); g.translate(i % 4 * 128 + 64, (i / 4 | 0) * 128 + 64); D[n](); g.restore(); g.fillStyle = g.strokeStyle = '#fff'; });
  const t = new T.CanvasTexture(c); t.flipY = false; return t;
}
class Particules {
  constructor(max = 900) {
    this.max = max; this.n = 0; this.p = []; const b = this.b = new T.BufferGeometry(), a = (n, k) => b.setAttribute(n, new T.BufferAttribute(new Float32Array(max * k), k).setUsage(T.DynamicDrawUsage));
    a('position', 3); a('teinte', 4); a('info', 3);
    this.u = { carte: { value: atlas() }, h: { value: 600 } };
    this.objet = new T.Points(b, new T.ShaderMaterial({ transparent: true, depthWrite: false, uniforms: this.u,
      vertexShader: 'attribute vec4 teinte;attribute vec3 info;uniform float h;varying vec4 c;varying vec2 f;void main(){c=teinte;f=info.yz;vec4 m=modelViewMatrix*vec4(position,1.);gl_Position=projectionMatrix*m;gl_PointSize=info.x*h*projectionMatrix[1][1]*.5/-m.z;}',
      fragmentShader: 'uniform sampler2D carte;varying vec4 c;varying vec2 f;void main(){vec2 p=gl_PointCoord-.5;float s=sin(f.y),k=cos(f.y);p=vec2(p.x*k-p.y*s,p.x*s+p.y*k)+.5;if(p.x<0.||p.y<0.||p.x>1.||p.y>1.)discard;float a=texture2D(carte,(p+vec2(mod(f.x,4.),floor(f.x/4.)))*.25).a*c.a;if(a<.01)discard;gl_FragColor=vec4(c.rgb,a);\n#include <colorspace_fragment>\n}' }));
    this.objet.frustumCulled = false; this.objet.renderOrder = 20;
  }
  /* o : forme, couleur, vie (s), taille, v [x,y,z], g gravité, flotte, tourne, grossit */
  emet(p, o) { if (this.p.length >= this.max) this.p.shift(); const c = new T.Color(o.couleur || '#fff'); this.p.push({ x: p[0], y: p[1], z: p[2], vx: 0, vy: .4, vz: 0, ...(o.v ? { vx: o.v[0], vy: o.v[1], vz: o.v[2] } : {}), g: o.g || 0, fl: o.flotte || 0, ph: Math.random() * 7, r: o.r ?? (Math.random() - .5) * .6, vr: o.tourne || 0, t: 0, vie: o.vie || 1.5, s: o.taille || .15, gr: o.grossit || 0, a: o.alpha ?? 1, f: FORMES.indexOf(o.forme || 'point'), c }); }
  avance(dt) {
    const P = this.p = this.p.filter(p => (p.t += dt) < p.vie), { position: q, teinte: c, info: f } = this.b.attributes;
    P.forEach((p, i) => { p.vy += p.g * dt; p.x += (p.vx + sin(p.t * 3 + p.ph) * p.fl) * dt; p.y += p.vy * dt; p.z += p.vz * dt; p.r += p.vr * dt; const k = p.t / p.vie, al = Math.min(1, k * 7, (1 - k) * 3) * p.a; q.setXYZ(i, p.x, p.y, p.z); c.setXYZW(i, p.c.r, p.c.g, p.c.b, al); f.setXYZ(i, p.s * (1 + p.gr * k) * Math.min(1, .35 + k * 9), p.f, p.r); });
    this.b.setDrawRange(0, P.length); q.needsUpdate = c.needsUpdate = f.needsUpdate = true;
  }
}
const H = Math.random, al = (a, b) => a + H() * (b - a), un = a => a[H() * a.length | 0];

/* ---------- auras : la pièce « Effet » de la recette, plus celles qui viennent toutes seules ---------- */
const AURAS = {
  rien: null,
  etincelles: { n: 5, f: r => ({ forme: 'etoile', couleur: un(['#ffffff', '#ffe27a', A.light(r.c3, .4)]), taille: al(.08, .2), vie: al(.7, 1.4), v: [0, al(.02, .2), 0], tourne: 1 }) },
  bulles: { n: 3.2, f: () => ({ forme: 'bulle', couleur: un(['#dff8ff', '#bff0ff']), taille: al(.1, .24), vie: al(1.8, 3), v: [0, al(.4, .7), 0], flotte: .3 }) },
  coeurs: { n: 2.4, f: () => ({ forme: 'coeur', couleur: un(['#ff5d8f', '#ff9ecb', '#ff3d6e']), taille: al(.13, .24), vie: al(1.5, 2.4), v: [0, al(.35, .6), 0], flotte: .35, r: al(-.3, .3) }) },
  braises: { n: 11, f: () => ({ forme: H() < .35 ? 'flamme' : 'point', couleur: un(['#ffcb2e', '#ff8f2e', '#ff5a4f']), taille: al(.07, .19), vie: al(.7, 1.5), v: [al(-.15, .15), al(.6, 1.1), 0], flotte: .5, grossit: -.7, r: 0 }), haut: 1 },
  neige: { n: 5, f: () => ({ forme: 'flocon', couleur: un(['#ffffff', '#cdeeff']), taille: al(.09, .17), vie: al(1.6, 2.6), v: [0, -al(.3, .55), 0], flotte: .35, tourne: .8 }), haut: 2 },
  notes: { n: 1.8, f: () => ({ forme: 'note', couleur: un(['#f0c83f', '#ff9ecb', '#8fe6ff']), taille: al(.2, .3), vie: al(1.5, 2.2), v: [al(-.2, .2), al(.4, .6), 0], flotte: .5, r: al(-.3, .3) }) },
  eclairs: { n: 4, f: () => ({ forme: 'eclair', couleur: un(['#ffe94a', '#ffffff', '#8fe6ff']), taille: al(.14, .3), vie: al(.18, .4), v: [0, 0, 0] }) },
  petales: { n: 3, f: () => ({ forme: 'petale', couleur: un(['#ffb8d9', '#ff9ecb', '#ffe3ef']), taille: al(.1, .18), vie: al(2, 3), v: [al(-.25, .1), -al(.25, .45), 0], flotte: .5, tourne: 1.6 }), haut: 2 },
  cosmos: { n: 5, f: () => ({ forme: H() < .4 ? 'etoile' : 'point', couleur: un(['#ffffff', '#b9a8ff', '#ff9df0', '#8fd0ff']), taille: al(.05, .15), vie: al(1.2, 2.4), v: [0, al(.02, .12), 0], tourne: .5 }) }
};
const AUTO = r => r.fin === 'cosmos' ? 'cosmos' : r.fin === 'givre' ? 'neige' : r.fin === 'or' ? 'etincelles' : r.sig === 'braise' || r.sig === 'flamme' ? 'braises' : r.sig === 'eclair' ? 'eclairs' : r.sig === 'bulles' ? 'bulles' : r.sig === 'fee' || r.sig === 'astre' ? 'etincelles' : r.sig === 'bourgeon' ? 'petales' : 'rien';

/* ---------- gestes : t avance de 0 à 1 ---------- */
const DUREE = { salut: 2.2, rire: 2.0, danse: 4.2, sursaut: 1.0, applaudir: 1.9, saut: .8, coeur: 1.7, gg: 1.8, facepalm: 2.0, etirement: 2.4, arrive: .9, part: .6 };

function perso(recette) {
  const r = O.full(recette), s = O.atelier.S[r.style], racine = new T.Group(), corps = new T.Group(); racine.add(corps);
  const v = { recette: r, racine, corps, etat: { parle: 0, muet: false, sourd: false, absent: false, ecrit: false, partage: false }, geste: null, ry: 0, base: [0, 0, 0], ph: H() * 40, regard: 0, cible: 0, prochain: 0, tilt: 0, prof: 0, hoche: 0, clin: al(1, 4), clinFin: 0, em: 0, vol: 0, lent: 0, cote: H() < .5 ? 0 : 1, hauteur: 2 };
  let api, tete, bras = [[0, 0], [0, 0]], plat, base0, jambes = [], H0 = 0;
  if (s.flat2d) { /* famille Pixel : une figurine plate, tournée vers la caméra */
    const c = A.canvas(320, 312), g = c.getContext('2d'), t = new T.CanvasTexture(c); t.colorSpace = T.SRGBColorSpace; t.magFilter = t.minFilter = T.NearestFilter; t.generateMipmaps = false;
    const m = new T.Mesh(new T.PlaneGeometry(2.46, 2.4), new T.MeshBasicMaterial({ map: t, alphaTest: .5, side: T.DoubleSide })); m.position.y = 1.0; m.castShadow = true; corps.add(m); let n = 0;
    plat = q => { if (n++ % 4) return; g.clearRect(0, 0, 320, 312); s.draw2d(g, 320, 312, { ...q, rot: 0 }, r, 0); t.needsUpdate = true; }; v.hauteur = 2.05;
  } else {
    const sc = new T.Scene(), f = A.FIN[r.fin], q = { ...r, c1: f(r.c1), c2: f(r.c2), c3: f(r.c3) }; api = s.build(sc, q); const podium = r.style === 'circuit' && r.sig === 'podium'; let gr = 0;
    for (const o of [...sc.children]) { if (o.isLight || o.type === 'Object3D') continue; let rayon = 0; if (o.isMesh) { o.geometry.computeBoundingSphere(); rayon = o.geometry.boundingSphere.radius; } const socle = o.isMesh && r.sig !== 'nuage' && (o.position.y < -.05 || rayon > .5 && o.position.y < .12); if (o.isGroup) gr++; if (socle || r.style === 'mare' && o.isMesh && o.position.y < 0 || r.style === 'mare' && o.isGroup && o.position.x < -.5 || podium && gr === 2 && o.isGroup) continue; corps.add(o); }
    corps.traverse(o => { if (o.name === 'tete' && !tete) tete = o; }); if (r.style === 'mouton') tete = tete.parent; H0 = tete.rotation.y; v.hauteur = api.head + .95; if (podium) base0 = -.2;
    if (['laine', 'doudou', 'farceur', 'circuit'].includes(r.style)) { const P = tete.parent, k = P.children.filter(o => o.isMesh).slice(1, 5); if (k.length === 4 && r.sig !== 'kart' && r.sig !== 'skate') for (const i of [0, 2]) jambes.push([k[i], k[i + 1], k[i].position.clone(), k[i + 1].position.clone()]); }
  }
  v.sansSiege = ['kart', 'skate'].includes(r.sig) || ['esprit', 'mouton'].includes(r.style);
  v.assis = k => { for (const [c, p, c0, p0] of jambes) { c.position.set(c0.x, c0.y + .1 * k, c0.z + .2 * k); c.rotation.x = -1.35 * k; p.position.set(p0.x, p0.y + .08 * k, p0.z + .34 * k); p.rotation.x = -.95 * k; } v.creux = jambes.length ? .1 * k : 0; };
  v.joue = (g, d) => { v.geste = { g, t: 0, d: d || DUREE[g] || 1.5 }; v.em = 0; };
  /* o : { t, dt, regarde: angle voulu ou null, P: Particules, calme } */
  v.avance = o => {
    const { dt } = o, t = o.t + v.ph, e = v.etat, G = v.geste; let k = 0, g = ''; if (G) { G.t += dt; k = G.t / G.d; g = G.g; if (k >= 1) { v.geste = null; if (g === 'part') racine.visible = false; g = ''; } }
    const dodo = e.absent && !g, parle = e.muet || dodo ? 0 : e.parle; v.vol = vers(v.vol, parle, 26, dt); v.lent = vers(v.lent, parle > .06 ? 1 : 0, 3, dt); v.prof = vers(v.prof, dodo ? 1 : 0, 1.6, dt);
    v.clin -= dt; if (v.clin < 0) { v.clinFin = .13; v.clin = H() < .18 ? .3 : al(2.2, 6); } v.clinFin -= dt; const blink = v.prof > .5 || v.clinFin > 0 || g === 'rire' && k < .85 || g === 'facepalm' ? 1 : 0;
    /* regard : la personne qui parle, sinon la tête se promène */
    v.prochain -= dt; if (v.prochain < 0) { v.prochain = al(1.4, 4.5); v.cible = o.regarde != null && H() < .82 ? o.regarde + al(-.08, .08) : al(-.55, .55); if (v.lent > .5) v.cible = al(-.4, .4); if (o.regarde != null && H() < .35) v.hoche = 1; } if (o.regarde != null && v.dernier !== o.qui) { v.dernier = o.qui; v.prochain = al(.1, .6); } v.regard = vers(v.regard, dodo ? 0 : clamp(v.cible, -.8, .8), 4.5, dt); v.hoche = Math.max(0, v.hoche - dt * 1.1);
    let y = 0, sx = 1, sy = 1, rz = 0, rx = 0, hx = 0, hz = 0, talk = v.vol; const env = smooth(Math.min(k * 5, (1 - k) * 5)), L = v.lent, bat = abs(sin(t * 6.6));
    /* bras au repos, qui parlent avec les mains */
    let b0 = [-.32 - sin(t * 1.7) * .05, 0], b1 = [.32 + sin(t * 1.7 + .6) * .05, 0]; const ge = L * (.35 + v.vol * .65), w0 = .5 + .5 * sin(t * 2.3), w1 = .5 + .5 * sin(t * 2.9 + 2);
    b0[0] -= ge * w0 * 1.25; b1[0] += ge * w1 * 1.35; b0[1] -= ge * w0 * .5; b1[1] -= ge * w1 * .5;
    if (e.sourd && !g) { b0 = [-2.05, -.35]; b1 = [2.05, -.35]; hz += sin(t * .9) * .04; } if (e.ecrit && !g) { b0 = [-.15, -1.1 + sin(t * 17) * .12]; b1 = [.15, -1.1 + sin(t * 17 + 2) * .12]; hx += .16; } if (e.partage && !g) { b0 = [-.45, -1.25]; b1 = [.45, -1.25]; } if (dodo) { b0 = [-.12, 0]; b1 = [.12, 0]; }
    hx += v.prof * (.3 + sin(t * 1.1) * .05) - L * v.vol * .1 + sin(v.hoche * PI * 4) * .11 * (v.hoche > 0 ? 1 : 0); hz += sin(t * .55) * .04 + L * sin(t * 2.1) * .055 + v.prof * .16; y += L * v.vol * .035; sy += sin(t * (dodo ? 1.1 : 2.1)) * (dodo ? .02 : .009); rx += L * .035;
    if (g === 'salut') { b1 = [.32 + (1.55 + sin(t * 11) * .4 - .32) * env, -.25 * env]; hz -= .14 * env; }
    if (g === 'rire') { y += bat * .07 * env; hx -= .2 * env; talk = Math.max(talk, (.45 + .45 * sin(t * 19)) * env); b0 = [-.55 * env - .3, -.8 * env]; b1 = [.55 * env + .3, -.8 * env]; rz += sin(t * 13) * .025 * env; }
    if (g === 'danse') { const m = o.t * PI * 2, h = abs(sin(m)); y += h * .2 * env; sx += (.5 - h) * .07 * env; sy -= (.5 - h) * .09 * env; rz += sin(m) * .1 * env; hz += sin(m + .6) * .13 * env; b0 = [-(.9 + sin(m) * 1.2) * env - .3, 0]; b1 = [(.9 - sin(m) * 1.2) * env + .3, 0]; }
    if (g === 'sursaut') { const j = sin(Math.min(1, k * 2.4) * PI); y += Math.max(0, j) * .42; sy += Math.max(0, j) * .12; b0 = [-1.95 * env, -.5 * env]; b1 = [1.95 * env, -.5 * env]; talk = Math.max(talk, .9 * env); hx -= .12 * env; }
    if (g === 'applaudir' || g === 'gg') { const m = sin(t * 17) * .2; b0 = [.18 + m, -1.45 * env]; b1 = [-.18 - m, -1.45 * env]; y += bat * .05 * env; if (g === 'gg') { b0 = [-(1.8 + sin(t * 15) * .3) * env, -.6 * env]; b1 = [(1.8 + sin(t * 15) * .3) * env, -.6 * env]; y += abs(sin(k * PI * 3)) * .22; talk = Math.max(talk, .7 * env); } }
    if (g === 'saut') { y += sin(k * PI) * .5; sy += cos(k * PI * 2) * -.09; sx += cos(k * PI * 2) * .06; b0 = [-1.7 * env, 0]; b1 = [1.7 * env, 0]; }
    if (g === 'coeur') { b0 = [.1, -1.3 * env]; b1 = [-.1, -1.3 * env]; hz += sin(t * 5) * .1 * env; }
    if (g === 'facepalm') { b1 = [.05, -2.35 * env]; hx += .26 * env; hz += sin(t * 5) * .05 * env; }
    if (g === 'etirement') { b0 = [-2.0 * env, -.3 * env]; b1 = [2.0 * env, -.3 * env]; sy += .06 * env; hx -= .15 * env; talk = Math.max(talk, .75 * smooth(sin(k * PI) * 1.4 - .3)); }
    if (g === 'arrive') { const q = smooth(k * 1.6), z = k > .55 ? sin((k - .55) * 22) * Math.exp(-(k - .55) * 9) * .2 : 0; y += (1 - q) * 3; sy += z; sx -= z * .7; b0 = [-2.3 * (1 - k), 0]; b1 = [2.3 * (1 - k), 0]; if (k > .5 && !G.pouf) { G.pouf = 1; (v.poufs = []).push([o.P, .2]); } }
    if (g === 'part') { const q = smooth(k); sx = sy = Math.max(.01, 1 - q); y += q * .3; if (!G.pouf && k > .5) { G.pouf = 1; (v.poufs = []).push([o.P, .8]); } }
    const bouge = [b0, b1], q = { t, talk, blink, rot: 0, bras: a => { if (a.length < 2) return; a.forEach((m, i) => { const c = bras[i]; c[0] = vers(c[0], bouge[i][0], 13, dt); c[1] = vers(c[1], bouge[i][1], 13, dt); m.rotation.set(c[1], 0, c[0]); }); } };
    v.pose = bras; if (plat) { plat(q); corps.scale.x = 1; corps.rotation.z = hz * .6 + rz; y += L * v.vol * .05; } else { const z0 = tete.rotation; z0.x = z0.z = 0; api.up(q); z0.y = H0 + v.regard; z0.x += hx; z0.z = z0.z * .55 + hz; corps.rotation.z = rz; }
    corps.rotation.x = rx; corps.scale.set(sx, sy, sx); corps.position.y = y + (base0 || 0) - (v.creux || 0);
    /* effets */
    const P = o.P; if (!P || !racine.visible) return; const at = (dx, dy, dz) => { const m = racine.localToWorld(new T.Vector3(dx, dy, dz)); return [m.x, m.y, m.z]; }, ks = racine.scale.x, E = (p, z) => { z.taille *= ks; if (z.v) z.v = z.v.map(n => n * ks); P.emet(at(...p), z); }; for (const q of (v.poufs || []).splice(0)) pouf(...q);
    v.em += dt; const tous = (n, f) => { const m = Math.floor(v.em * n) - Math.floor((v.em - dt) * n); for (let i = 0; i < m; i++) f(); };
    if (o.aura !== false) { const a = AURAS[r.effet && r.effet !== 'auto' ? r.effet : AUTO(r)]; if (a) { v.ea = (v.ea || 0) + dt * a.n * 1.6 * (o.dense || 1) * (1 + L * 1.2 + v.vol); while (v.ea > 1) { v.ea--; const an = al(0, 2 * PI), R = al(.75, 1.15), h = a.haut === 1 ? al(v.hauteur - .5, v.hauteur + .1) : a.haut === 2 ? al(v.hauteur * .8, v.hauteur + .5) : al(.3, v.hauteur + .2); E([a.haut === 1 ? al(-.4, .4) : cos(an) * R, h, a.haut === 1 ? -.1 : sin(an) * .7], (z => (z.taille *= 1.25 * (o.gros || 1), z))(a.f(r))); } } }
    if (v.vol > .72 && L > .5) tous(5, () => E([al(-.3, .3), v.hauteur + .05, .3], { forme: 'note', couleur: un(['#f0c83f', '#ff9ecb', '#8fe6ff']), taille: al(.16, .24), vie: 1.1, v: [al(-.5, .5), al(.6, 1), 0], flotte: .4 }));
    if (v.prof > .6) tous(.8, () => E([.45, v.hauteur - .15, .3], { forme: 'zzz', couleur: '#ffffff', taille: .26, vie: 2.4, v: [.18, .38, 0], flotte: .2, grossit: .7, r: -.2 }));
    if (g === 'coeur') tous(9, () => E([al(-.5, .5), v.hauteur * .7, .6], AURAS.coeurs.f())); if (g === 'gg') tous(26, () => E([al(-.6, .6), v.hauteur, .1], { forme: 'confetti', couleur: un(['#ff5a4f', '#ffcb2e', '#25c4c1', '#55b4ff', '#ff82bd', '#8d5cf0']), taille: al(.1, .18), vie: al(1, 1.8), v: [al(-1.3, 1.3), al(1.6, 3), al(-.4, .6)], g: -4.2, tourne: al(-9, 9) }));
    if (g === 'sursaut' && !G.fait) { G.fait = 1; E([.05, v.hauteur + .4, .2], { forme: 'exclamation', couleur: '#f0c83f', taille: .6, vie: .9, v: [0, .25, 0], r: .12 }); } if (g === 'danse') tous(3, () => E([al(-.8, .8), v.hauteur, .2], AURAS.notes.f()));
    if (g === 'rire') tous(4, () => E([un([-1, 1]) * .8, v.hauteur * .75, .4], { forme: 'goutte', couleur: '#9fe8ff', taille: .13, vie: .7, v: [al(-.4, .4), .5, 0], g: -2.5 }));
    function pouf(P2, h) { if (P2) for (let i = 0; i < 16; i++) { const a = i / 16 * 2 * PI; E([cos(a) * .5, h, sin(a) * .5], { forme: i % 3 ? 'fumee' : 'etoile', couleur: i % 3 ? '#ffffff' : '#f0c83f', taille: al(.25, .45), vie: al(.4, .8), v: [cos(a) * 1.5, al(.2, 1), sin(a) * 1.2], alpha: .9, grossit: .6 }); } }
  };
  v.libere = () => { racine.removeFromParent(); racine.traverse(m => { if (m.geometry) m.geometry.dispose(); if (m.material) for (const x of [].concat(m.material)) { for (const k of ['map', 'bumpMap', 'emissiveMap']) if (x[k] && !x[k].keep) x[k].dispose(); x.dispose(); } }); };
  return v;
}
O.SLOTS.effet = ['Effet', [['auto', 'Selon le perso'], ['rien', 'Aucun'], ['etincelles', 'Étincelles'], ['bulles', 'Bulles'], ['coeurs', 'Cœurs'], ['braises', 'Braises'], ['neige', 'Neige'], ['notes', 'Notes'], ['eclairs', 'Éclairs'], ['petales', 'Pétales'], ['cosmos', 'Cosmos']]];
window.ONDVIE = { perso, Particules, FORMES, AURAS, AUTO, DUREE, al, un, vers, smooth, clamp };
})();
