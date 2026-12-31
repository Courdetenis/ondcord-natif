// Nuanceurs de three.js r160 et de `reference/`. Calculs dans l'espace de la vue, comme three.js.
// La cible n'est pas sRGB : l'encodage se fait ici, donc le mélange, la brume et le lissage
// travaillent sur des valeurs encodées, comme sur le canvas WebGL.
const PI = 3.141592653589793;
const CARTE = 1u;
const RELIEF = 2u;
const EMISSION = 4u;
const FACETTES = 8u;
const SOMMETS = 16u;
const BRUME = 32u;
const OPAQUE = 64u;
const LUEUR = 128u;

struct Hemi { dir: vec4f, ciel: vec4f, sol: vec4f }
struct Dir { dir: vec4f, couleur: vec4f }
/// pos.w : distance, couleur.w : décroissance
struct Ponct { pos: vec4f, couleur: vec4f }
struct Image {
    vue: mat4x4f,
    proj: mat4x4f,
    ombre: mat4x4f,
    /// w : hauteur / largeur
    camera: vec4f,
    ambiante: vec4f,
    brume: vec4f,
    /// brume près, loin, biais, biais_normale
    reglages: vec4f,
    /// directionnelles, ponctuelles, hémisphères, 1 si la première directionnelle a une ombre
    nombres: vec4u,
    hemis: array<Hemi, 4>,
    dirs: array<Dir, 4>,
    ponct: array<Ponct, 16>,
}
struct Objet {
    monde: mat4x4f,
    mv: mat4x4f,
    /// Matrice des normales ; en w : reçoit l'ombre, signe de la face, double face.
    n0: vec4f,
    n1: vec4f,
    n2: vec4f,
}
struct Materiau {
    /// w : opacité
    couleur: vec4f,
    /// w : env
    emission: vec4f,
    /// w : rugosité du lustre
    lustre: vec4f,
    /// rugosité, métal, vernis, rugosité du vernis
    surface: vec4f,
    /// force, indice, épaisseur, force du relief
    irisation: vec4f,
    /// w : alpha_test
    lueur: vec4f,
    rep: vec4f,
    /// répétition de l'émission, longueur ou épaisseur, densité
    divers: vec4f,
    visage: vec4f,
    /// drapeaux, couches
    drapeaux: vec4u,
}
@group(0) @binding(0) var<uniform> image: Image;
@group(0) @binding(1) var env: texture_2d<f32>;
@group(0) @binding(2) var env_filtre: sampler;
@group(0) @binding(3) var ombre: texture_depth_2d;
@group(0) @binding(4) var ombre_filtre: sampler_comparison;
@group(1) @binding(0) var<uniform> objet: Objet;
@group(1) @binding(1) var<uniform> mat: Materiau;
@group(2) @binding(0) var carte: texture_2d<f32>;
@group(2) @binding(1) var carte_filtre: sampler;
@group(2) @binding(2) var relief: texture_2d<f32>;
@group(2) @binding(3) var relief_filtre: sampler;
@group(2) @binding(4) var emission: texture_2d<f32>;
@group(2) @binding(5) var emission_filtre: sampler;

fn a(drapeau: u32) -> bool { return (mat.drapeaux.x & drapeau) != 0u; }
fn sature(x: f32) -> f32 { return clamp(x, 0., 1.); }
fn retourne(uv: vec2f) -> vec2f { return vec2f(uv.x, 1. - uv.y); }
/// dFdy de WebGL : l'axe y de l'écran monte.
fn dfdy(v: vec3f) -> vec3f { return -dpdy(v); }

/// colorspace_fragment, opaque_fragment et fog_fragment
fn sortie(lin: vec3f, alpha: f32, z: f32) -> vec4f {
    let l = max(lin, vec3f(0.));
    var c = select(pow(l, vec3f(.41666)) * 1.055 - .055, l * 12.92, l <= vec3f(.0031308));
    if a(BRUME) && image.brume.w > 0. {
        c = mix(c, image.brume.rgb, smoothstep(image.reglages.x, image.reglages.y, z));
    }
    return vec4f(c, select(alpha, 1., a(OPAQUE)));
}

struct Sommet {
    @location(0) p: vec3f,
    @location(1) n: vec3f,
    @location(2) uv: vec2f,
    @location(3) couleur: vec3f,
}
struct Passage {
    @builtin(position) pos: vec4f,
    @location(0) p: vec3f,
    @location(1) n: vec3f,
    @location(2) uv: vec2f,
    @location(3) couleur: vec3f,
    @location(4) ombre: vec3f,
}
fn unite(v: vec3f) -> vec3f { return v / max(length(v), 1e-20); }

@vertex fn vs(s: Sommet) -> Passage {
    var o: Passage;
    let p = objet.mv * vec4f(s.p, 1.);
    let n = unite(mat3x3f(objet.n0.xyz, objet.n1.xyz, objet.n2.xyz) * s.n) * objet.n1.w;
    o.pos = image.proj * p;
    o.p = p.xyz;
    o.n = n;
    o.uv = s.uv;
    o.couleur = s.couleur;
    let monde = objet.monde * vec4f(s.p, 1.) + vec4f((vec4f(n, 0.) * image.vue).xyz * image.reglages.w, 0.);
    o.ombre = (image.ombre * monde).xyz;
    return o;
}

struct Ombree { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs_ombre(s: Sommet) -> Ombree {
    return Ombree(image.ombre * objet.monde * vec4f(s.p, 1.), s.uv);
}
@fragment fn fs_ombre(e: Ombree) {
    if textureSample(carte, carte_filtre, retourne(e.uv * mat.rep.xy)).a < mat.lueur.w { discard; }
}

/// PCFSoft : les 16 lectures de three.js, pondérées [1 - f, 1, 1, f] par axe, en 4 lectures linéaires.
fn eclaire(coord: vec3f) -> f32 {
    let uv = coord.xy * vec2f(.5, -.5) + .5;
    if any(uv < vec2f(0.)) || any(uv > vec2f(1.)) || coord.z + image.reglages.z > 1. { return 1.; }
    let taille = vec2f(textureDimensions(ombre));
    let z = coord.z + image.reglages.z;
    let f = fract(uv * taille + .5);
    let base = uv * taille - f;
    let w0 = 2. - f;
    let w1 = 1. + f;
    let t0 = (base - 1. + 1. / w0) / taille;
    let t1 = (base + 1. + f / w1) / taille;
    return (w0.x * w0.y * textureSampleCompareLevel(ombre, ombre_filtre, t0, z)
        + w1.x * w0.y * textureSampleCompareLevel(ombre, ombre_filtre, vec2f(t1.x, t0.y), z)
        + w0.x * w1.y * textureSampleCompareLevel(ombre, ombre_filtre, vec2f(t0.x, t1.y), z)
        + w1.x * w1.y * textureSampleCompareLevel(ombre, ombre_filtre, t1, z)) / 9.;
}

struct Lumiere { dir: vec3f, couleur: vec3f }
fn ponctuelle(i: u32, p: vec3f) -> Lumiere {
    let l = image.ponct[i];
    let v = l.pos.xyz - p;
    let d = length(v);
    var k = 1. / max(pow(d, l.couleur.w), .01);
    if l.pos.w > 0. {
        let q = d / l.pos.w;
        let r = sature(1. - q * q * q * q);
        k *= r * r;
    }
    return Lumiere(v / d, l.couleur.rgb * k);
}
fn ambiance(n: vec3f) -> vec3f {
    var c = image.ambiante.rgb;
    for (var i = 0u; i < image.nombres.z; i++) {
        let h = image.hemis[i];
        c += mix(h.sol.rgb, h.ciel.rgb, .5 * dot(n, h.dir.xyz) + .5);
    }
    return c;
}

/// Couleur et alpha de base : opacité, texture, couleurs de sommets, alpha_test.
fn base(e: Passage) -> vec4f {
    var c = mat.couleur;
    if a(CARTE) { c *= textureSample(carte, carte_filtre, retourne(e.uv * mat.rep.xy)); }
    if a(SOMMETS) { c = vec4f(c.rgb * e.couleur, c.a); }
    return c;
}
fn emise(e: Passage) -> vec3f {
    var c = mat.emission.rgb;
    if a(EMISSION) { c *= textureSample(emission, emission_filtre, retourne(e.uv * mat.divers.xy)).rgb; }
    return c;
}
/// normal_fragment_begin
fn normale(e: Passage, face: f32) -> vec3f {
    if a(FACETTES) { return normalize(cross(dpdx(e.p), dfdy(e.p))); }
    return normalize(e.n) * select(1., face, objet.n2.w > 0.);
}
/// bumpmap_pars_fragment
fn bosse(e: Passage, n: vec3f, face: f32) -> vec3f {
    let uv = e.uv * mat.rep.zw;
    let dx = dpdx(uv);
    let dy = -dpdy(uv);
    let k = mat.irisation.w * objet.n1.w;
    let h = textureSample(relief, relief_filtre, retourne(uv)).x;
    let d = k * vec2f(textureSample(relief, relief_filtre, retourne(uv + dx)).x - h,
        textureSample(relief, relief_filtre, retourne(uv + dy)).x - h);
    let sx = unite(dpdx(e.p));
    let sy = unite(dfdy(e.p));
    let r1 = cross(sy, n);
    let r2 = cross(n, sx);
    let det = dot(sx, r1) * face;
    return normalize(abs(det) * n - sign(det) * (d.x * r1 + d.y * r2));
}

fn schlick(f0: vec3f, f90: f32, vh: f32) -> vec3f {
    let f = exp2((-5.55473 * vh - 6.98316) * vh);
    return f0 * (1. - f) + f90 * f;
}
fn d_ggx(alpha: f32, nh: f32) -> f32 {
    let a2 = alpha * alpha;
    let d = nh * nh * (a2 - 1.) + 1.;
    return a2 / (PI * d * d);
}
fn v_ggx(alpha: f32, nl: f32, nv: f32) -> f32 {
    let a2 = alpha * alpha;
    let gv = nl * sqrt(a2 + (1. - a2) * nv * nv);
    let gl = nv * sqrt(a2 + (1. - a2) * nl * nl);
    return .5 / max(gv + gl, 1e-6);
}
fn lustre_direct(nl: f32, nv: f32, nh: f32, rugosite: f32) -> f32 {
    let inv = 1. / (rugosite * rugosite);
    let s2 = max(1. - nh * nh, .0078125);
    let d = (2. + inv) * pow(s2, inv * .5) / (2. * PI);
    return d * sature(1. / (4. * (nl + nv - nl * nv)));
}
fn lustre_ambiant(nv: f32, r: f32) -> f32 {
    let r2 = r * r;
    let bas = r < .25;
    let a = select(-8.48 * r2 + 14.3 * r - 9.95, -339.2 * r2 + 161.4 * r - 25.9, bas);
    let b = select(1.97 * r2 - 3.27 * r + .72, 44. * r2 - 23.7 * r + 3.26, bas);
    return sature((exp(a * nv + b) + select(.1 * (r - .25), 0., bas)) / PI);
}
fn dfg(nv: f32, rugosite: f32) -> vec2f {
    let r = rugosite * vec4f(-1., -.0275, -.572, .022) + vec4f(1., .0425, 1.04, -.04);
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    return vec2f(-1.04, 1.04) * a004 + r.zw;
}

fn mip_de(r: f32) -> f32 {
    if r >= .8 { return (1. - r) / .2 - 2.; }
    if r >= .4 { return (.8 - r) * 3. / .4 - 1.; }
    if r >= .305 { return (.4 - r) / .095 + 2.; }
    if r >= .21 { return (.305 - r) / .095 + 3.; }
    return -2. * log2(1.16 * r);
}
fn lit_env(vue: vec3f, rugosite: f32) -> vec3f {
    let d = normalize((vec4f(vue, 0.) * image.vue).xyz);
    let mip = clamp(mip_de(rugosite), -2., 8.);
    let bas = floor(mip);
    let f = mip - bas;
    let c = lit_cube(env, env_filtre, d, bas);
    if f == 0. { return c * mat.emission.w; }
    return mix(c, lit_cube(env, env_filtre, d, bas + 1.), f) * mat.emission.w;
}
fn reflet(v: vec3f, n: vec3f, rugosite: f32) -> vec3f {
    return lit_env(normalize(mix(reflect(-v, n), n, rugosite * rugosite)), rugosite);
}

fn sensibilite(opd: f32, dec: vec3f) -> vec3f {
    let phase = 2. * PI * opd * 1e-9;
    let variance = vec3f(4.3278e+09, 9.3046e+09, 6.6121e+09);
    var xyz = vec3f(5.4856e-13, 4.4201e-13, 5.2481e-13) * sqrt(2. * PI * variance)
        * cos(vec3f(1.6810e+06, 1.7953e+06, 2.2084e+06) * phase + dec) * exp(-phase * phase * variance);
    xyz.x += 9.7470e-14 * sqrt(2. * PI * 4.5282e+09) * cos(2.2399e+06 * phase + dec.x) * exp(-4.5282e+09 * phase * phase);
    xyz /= 1.0685e-7;
    return mat3x3f(3.2404542, -.9692660, .0556434, -1.5371385, 1.8760108, -.2040259, -.4985314, .0415560, 1.0572252) * xyz;
}
fn f0_de(sortant: vec3f, entrant: f32) -> vec3f {
    let q = (sortant - entrant) / (sortant + entrant);
    return q * q;
}
/// evalIridescence, depuis l'air
fn irisation(indice: f32, c1: f32, epaisseur: f32, f0: vec3f) -> vec3f {
    let ior = mix(1., indice, smoothstep(0., .03, epaisseur));
    let cos2 = 1. - (1. - c1 * c1) / (ior * ior);
    if cos2 < 0. { return vec3f(1.); }
    let c2 = sqrt(cos2);
    let r12 = schlick(f0_de(vec3f(ior), 1.), 1., c1).x;
    let t121 = 1. - r12;
    let phi21 = select(PI, 0., ior < 1.);
    let racine = sqrt(clamp(f0, vec3f(0.), vec3f(.9999)));
    let base_ior = (1. + racine) / (1. - racine);
    let r23 = schlick(f0_de(base_ior, ior), 1., c2);
    let phi = phi21 + select(vec3f(0.), vec3f(PI), base_ior < vec3f(ior));
    let opd = 2. * ior * epaisseur * c2;
    let r123 = clamp(r12 * r23, vec3f(1e-5), vec3f(.9999));
    let r = sqrt(r123);
    let rs = t121 * t121 * r23 / (1. - r123);
    var i = r12 + rs;
    var cm = rs - t121;
    for (var m = 1; m <= 2; m++) {
        cm *= r;
        i += cm * 2. * sensibilite(f32(m) * opd, f32(m) * phi);
    }
    return max(i, vec3f(0.));
}

/// meshphysical.glsl.js
@fragment fn fs_physique(e: Passage, @builtin(front_facing) devant: bool) -> @location(0) vec4f {
    let face = select(-1., 1., devant);
    let c = base(e);
    if c.a < mat.lueur.w { discard; }
    let n0 = normale(e, face);
    var n = n0;
    if a(RELIEF) { n = bosse(e, n0, face); }
    let em = emise(e);
    let v = normalize(-e.p);

    let metal = mat.surface.y;
    let diffus = c.rgb * (1. - metal);
    let dxy = max(abs(dpdx(n0)), abs(dpdy(n0)));
    let grain = max(max(dxy.x, dxy.y), dxy.z);
    let rug = min(max(mat.surface.x, .0525) + grain, 1.);
    let alpha = rug * rug;
    let f0 = mix(vec3f(.04), c.rgb, metal);
    let vernis = sature(mat.surface.z);
    let rug_vernis = min(max(mat.surface.w, .0525) + grain, 1.);
    let alpha_vernis = rug_vernis * rug_vernis;
    let lustre = any(mat.lustre.rgb > vec3f(0.));
    let rug_lustre = clamp(mat.lustre.w, .07, 1.);
    let nv = sature(dot(n, v));
    let nv_vernis = sature(dot(n0, v));
    let iris = select(sature(mat.irisation.x), 0., mat.irisation.z == 0.);
    var f_iris = vec3f(0.);
    if iris > 0. { f_iris = irisation(mat.irisation.y, nv, mat.irisation.z, f0); }

    var dif = vec3f(0.);
    var spec = vec3f(0.);
    var spec_vernis = vec3f(0.);
    var spec_lustre = vec3f(0.);
    var jour = 1.;
    if image.nombres.w == 1u && objet.n0.w > 0. { jour = eclaire(e.ombre); }
    let total = image.nombres.x + image.nombres.y;
    for (var i = 0u; i < total; i++) {
        var l: Lumiere;
        if i < image.nombres.x {
            l = Lumiere(image.dirs[i].dir.xyz, image.dirs[i].couleur.rgb);
            if i == 0u { l.couleur *= jour; }
        } else {
            l = ponctuelle(i - image.nombres.x, e.p);
        }
        let nl = sature(dot(n, l.dir));
        let k = sature(dot(n0, l.dir));
        // Trop loin, dans l'ombre ou de dos : cette lampe n'ajoute rien.
        if all(l.couleur == vec3f(0.)) || max(nl, k) == 0. { continue; }
        let h = normalize(l.dir + v);
        let nh = sature(dot(n, h));
        let vh = sature(dot(v, h));
        let recu = nl * l.couleur;
        if vernis > 0. {
            spec_vernis += k * l.couleur * schlick(vec3f(.04), 1., vh)
                * v_ggx(alpha_vernis, k, nv_vernis) * d_ggx(alpha_vernis, sature(dot(n0, h)));
        }
        if lustre { spec_lustre += recu * mat.lustre.rgb * lustre_direct(nl, nv, nh, rug_lustre); }
        let f = mix(schlick(f0, 1., vh), f_iris, iris);
        spec += recu * f * v_ggx(alpha, nl, nv) * d_ggx(alpha, nh);
        dif += recu * diffus / PI;
    }
    dif += ambiance(n) * diffus / PI;

    let env_diffus = lit_env(n, 1.);
    if vernis > 0. {
        let k = dfg(nv_vernis, rug_vernis);
        spec_vernis += reflet(v, n0, rug_vernis) * (.04 * k.x + k.y);
    }
    if lustre { spec_lustre += env_diffus * PI * mat.lustre.rgb * lustre_ambiant(nv, rug_lustre); }
    let k = dfg(nv, rug);
    let fr = mix(f0, f_iris, iris);
    let simple = fr * k.x + k.y;
    let ems = 1. - (k.x + k.y);
    let moyen = fr + (1. - fr) * .047619;
    let multiple = simple * moyen / (1. - ems * moyen) * ems;
    let somme = simple + multiple;
    spec += reflet(v, n, rug) * simple + multiple * env_diffus;
    dif += diffus * (1. - max(max(somme.x, somme.y), somme.z)) * env_diffus;

    var s = dif + spec + em;
    if lustre {
        s = s * (1. - .157 * max(max(mat.lustre.x, mat.lustre.y), mat.lustre.z)) + spec_lustre;
    }
    if vernis > 0. {
        s = s * (1. - vernis * schlick(vec3f(.04), 1., nv_vernis)) + spec_vernis * vernis;
    }
    if a(LUEUR) {
        s += mat.lueur.rgb * (pow(max(1. - max(dot(n, v), 0.), 0.), 2.2) * 1.25 + .1);
    }
    return sortie(s, c.a, -e.p.z);
}

/// meshtoon.glsl.js avec le dégradé 125, 200, 255
@fragment fn fs_dessin(e: Passage, @builtin(front_facing) devant: bool) -> @location(0) vec4f {
    let face = select(-1., 1., devant);
    let c = base(e);
    if c.a < mat.lueur.w { discard; }
    var n = normale(e, face);
    if a(RELIEF) { n = bosse(e, n, face); }
    let em = emise(e);
    var recu = ambiance(n);
    var jour = 1.;
    if image.nombres.w == 1u && objet.n0.w > 0. { jour = eclaire(e.ombre); }
    let total = image.nombres.x + image.nombres.y;
    for (var i = 0u; i < total; i++) {
        var l: Lumiere;
        if i < image.nombres.x {
            l = Lumiere(image.dirs[i].dir.xyz, image.dirs[i].couleur.rgb);
            if i == 0u { l.couleur *= jour; }
        } else {
            l = ponctuelle(i - image.nombres.x, e.p);
        }
        let x = dot(n, l.dir) * .5 + .5;
        recu += l.couleur * select(select(1., 200. / 255., x < 2. / 3.), 125. / 255., x < 1. / 3.);
    }
    return sortie(recu * c.rgb / PI + em, c.a, -e.p.z);
}

@fragment fn fs_basique(e: Passage) -> @location(0) vec4f {
    let c = base(e);
    if c.a < mat.lueur.w { discard; }
    return sortie(c.rgb, c.a, -e.p.z);
}

/// hullMat
@vertex fn vs_coque(s: Sommet) -> @builtin(position) vec4f {
    return image.proj * objet.mv * vec4f(s.p + unite(s.n) * mat.divers.z, 1.);
}
@fragment fn fs_coque() -> @location(0) vec4f { return sortie(mat.couleur.rgb, 1., 0.); }

fn coin(i: u32) -> vec2f {
    return vec2f(select(-.5, .5, i == 1u || i == 2u || i == 4u), select(-.5, .5, i == 2u || i == 4u || i == 5u));
}
/// sprite.glsl.js
@vertex fn vs_sprite(@builtin(vertex_index) i: u32) -> Passage {
    var o: Passage;
    let q = coin(i);
    var p = objet.mv[3];
    p += vec4f(q * vec2f(length(objet.monde[0].xyz), length(objet.monde[1].xyz)), 0., 0.);
    o.pos = image.proj * p;
    o.p = p.xyz;
    o.uv = q + .5;
    return o;
}

/// fur
struct Poil {
    @builtin(position) pos: vec4f,
    @location(0) b: vec3f,
    @location(1) n: vec3f,
    @location(2) monde: vec3f,
    @location(3) uv: vec2f,
    @location(4) @interpolate(flat) h: f32,
}
@vertex fn vs_fourrure(s: Sommet, @builtin(instance_index) couche: u32) -> Poil {
    var o: Poil;
    let h = f32(couche) / f32(max(mat.drapeaux.y, 2u) - 1u);
    let long = mat.divers.z;
    var k = 1.;
    if mat.visage.z > 0. && s.p.z > 0. {
        k = mix(.12, 1., smoothstep(.55, 1.05, length((s.p.xy - mat.visage.xy) / mat.visage.zw)));
    }
    let q = s.p + s.n * h * long * k + vec3f(0., -1., 0.) * h * h * long * k * .5;
    let m = objet.monde * vec4f(q, 1.);
    o.pos = image.proj * image.vue * m;
    o.b = s.p;
    o.n = unite((objet.monde * vec4f(s.n, 0.)).xyz);
    o.monde = m.xyz;
    o.uv = s.uv;
    o.h = h;
    return o;
}
fn hasard(v: vec3f) -> f32 {
    let p = fract(v * .3183099 + .1) * 17.;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}
@fragment fn fs_fourrure(e: Poil) -> @location(0) vec4f {
    var c = mat.couleur.rgb;
    if a(CARTE) { c = textureSample(carte, carte_filtre, retourne(e.uv)).rgb; }
    let q = mat3x3f(.36, .48, -.8, -.8, .6, 0., .48, .64, .6) * e.b * mat.divers.w * vec3f(1., 1.07, .93) + 3.7;
    let i = floor(q);
    let r = hasard(i);
    let h = e.h;
    let d = length(fract(q) - .5 - .22 * (vec3f(hasard(i + 3.), hasard(i + 5.), hasard(i + 9.)) - .5));
    if h > 0. && (h > r * .75 + .25 || d > .64 * (1. - h * .72)) { discard; }
    let pointe = mix(c, vec3f(1.), .3);
    let v = normalize(image.camera.xyz - e.monde);
    let l = .5 + .5 * dot(e.n, normalize(vec3f(-.45, .8, .65)));
    let bord = pow(max(1. - max(dot(e.n, v), 0.), 0.), 2.4);
    var k = mix(c * .5, mix(c, pointe, h * .6), .3 + .7 * h);
    k *= .62 + .75 * l * l;
    k += pointe * bord * .38 * h;
    k *= .92 + .16 * hasard(i + 7.);
    return sortie(k, 1., 0.);
}

/// Particules de ondvie.js
struct Grain {
    @location(0) p: vec3f,
    @location(1) taille: f32,
    @location(2) couleur: vec4f,
    @location(3) forme: f32,
    @location(4) angle: f32,
}
struct Vol {
    @builtin(position) pos: vec4f,
    @location(0) coin: vec2f,
    @location(1) @interpolate(flat) couleur: vec4f,
    @location(2) @interpolate(flat) f: vec2f,
}
@vertex fn vs_points(g: Grain, @builtin(vertex_index) i: u32) -> Vol {
    let q = coin(i);
    var p = image.proj * image.vue * vec4f(g.p, 1.);
    // `gl_PointSize` en pixels : même côté sur les deux axes.
    p += vec4f(q * g.taille * image.proj[1][1] * vec2f(image.camera.w, 1.), 0., 0.);
    return Vol(p, vec2f(q.x, -q.y), g.couleur, vec2f(g.forme, g.angle));
}
@fragment fn fs_points(e: Vol) -> @location(0) vec4f {
    let s = sin(e.f.y);
    let k = cos(e.f.y);
    let p = vec2f(e.coin.x * k - e.coin.y * s, e.coin.x * s + e.coin.y * k) + .5;
    let alpha = textureSample(carte, carte_filtre, (p + vec2f(e.f.x % 4., floor(e.f.x / 4.))) * .25).a * e.couleur.a;
    if any(p < vec2f(0.)) || any(p > vec2f(1.)) || alpha < .01 { discard; }
    let c = max(e.couleur.rgb, vec3f(0.));
    return vec4f(select(pow(c, vec3f(.41666)) * 1.055 - .055, c * 12.92, c <= vec3f(.0031308)), alpha);
}
