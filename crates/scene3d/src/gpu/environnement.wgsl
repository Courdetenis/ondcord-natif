// PMREMGenerator.fromScene de la scène de `boot()`. La ligne 0 de l'atlas est v = 0, comme en WebGL.
struct Flou {
    origine: vec2f,
    cote: f32,
    mip: f32,
    pole: vec3f,
    pas: f32,
    latitude: u32,
    nombre: u32,
    vide: vec2u,
    poids: array<vec4f, 5>,
}
struct Panneau { centre: vec4f, x: vec4f, y: vec4f, couleur: vec4f }
struct Boite { fond: vec4f, panneaux: array<Panneau, 5> }
@group(0) @binding(0) var<uniform> flou: Flou;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var filtre: sampler;
@group(0) @binding(0) var<uniform> boite: Boite;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1u) * 4. - 1., f32(i & 2u) * 2. - 1., 0., 1.);
}
fn direction(uv: vec2f, face: u32) -> vec3f {
    let p = 2. * uv - 1.;
    switch face {
        case 0u: { return vec3f(1., p.y, p.x); }
        case 1u: { return vec3f(-p.x, 1., -p.y); }
        case 2u: { return vec3f(-p.x, p.y, 1.); }
        case 3u: { return vec3f(-1., p.y, -p.x); }
        case 4u: { return vec3f(-p.x, -1., p.y); }
        default: { return vec3f(p.x, p.y, -1.); }
    }
}
// Les panneaux se voient depuis l'origine : un rayon par texel vaut le dessin de three.js.
@fragment fn fs_scene(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let case_ = floor(pos.xy / 256.);
    let d = direction(fract(pos.xy / 256.), u32(case_.x + 3. * case_.y));
    var loin = 1e9;
    var c = boite.fond.rgb;
    for (var i = 0; i < 5; i++) {
        let p = boite.panneaux[i];
        let n = cross(p.x.xyz, p.y.xyz);
        let t = dot(p.centre.xyz, n) / dot(d, n);
        let q = d * t - p.centre.xyz;
        if t > 0. && t < loin && abs(dot(q, p.x.xyz)) <= p.x.w && abs(dot(q, p.y.xyz)) <= p.y.w {
            loin = t;
            c = p.couleur.rgb;
        }
    }
    return vec4f(c, 1.);
}
fn echantillon(d: vec3f, axe: vec3f, theta: f32) -> vec3f {
    let k = cos(theta);
    return lit_cube(source, filtre, d * k + cross(axe, d) * sin(theta) + axe * dot(axe, d) * (1. - k), flou.mip);
}
@fragment fn fs_flou(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = (pos.xy - flou.origine) / flou.cote;
    let case_ = floor(p);
    // Les bords débordent d'un texel : `min = -1 / (taille - 2)`.
    let uv = (fract(p) * flou.cote - 1.) / (flou.cote - 2.);
    let d = direction(uv, u32(case_.x + 3. * case_.y));
    var axe = select(cross(flou.pole, d), flou.pole, flou.latitude == 1u);
    if all(axe == vec3f(0.)) { axe = vec3f(d.z, 0., -d.x); }
    axe = normalize(axe);
    var c = flou.poids[0].x * echantillon(d, axe, 0.);
    for (var i = 1u; i < flou.nombre; i++) {
        let w = flou.poids[i / 4u][i % 4u];
        let theta = flou.pas * f32(i);
        c += w * (echantillon(d, axe, -theta) + echantillon(d, axe, theta));
    }
    return vec4f(c, 1.);
}
