// cube_uv_reflection_fragment : lecture de l'atlas CubeUV de three.js (768 × 1024, faces de 256).
fn face_de(d: vec3f) -> f32 {
    let a = abs(d);
    if a.x > a.z {
        if a.x > a.y { return select(3., 0., d.x > 0.); }
        return select(4., 1., d.y > 0.);
    }
    if a.z > a.y { return select(5., 2., d.z > 0.); }
    return select(4., 1., d.y > 0.);
}
fn uv_de(d: vec3f, face: f32) -> vec2f {
    var uv: vec2f;
    if face == 0. { uv = vec2f(d.z, d.y) / abs(d.x); }
    else if face == 1. { uv = vec2f(-d.x, -d.z) / abs(d.y); }
    else if face == 2. { uv = vec2f(-d.x, d.y) / abs(d.z); }
    else if face == 3. { uv = vec2f(-d.z, d.y) / abs(d.x); }
    else if face == 4. { uv = vec2f(-d.x, d.z) / abs(d.y); }
    else { uv = vec2f(d.x, d.y) / abs(d.z); }
    return .5 * (uv + 1.);
}
fn lit_cube(t: texture_2d<f32>, s: sampler, d: vec3f, mip: f32) -> vec3f {
    var face = face_de(d);
    let filtre = max(4. - mip, 0.);
    let cote = exp2(max(mip, 4.));
    var uv = uv_de(d, face) * (cote - 2.) + 1.;
    if face > 2. {
        uv.y += cote;
        face -= 3.;
    }
    uv.x += face * cote + filtre * 48.;
    uv.y += 4. * (256. - cote);
    return textureSampleLevel(t, s, uv / vec2f(768., 1024.), 0.).rgb;
}
