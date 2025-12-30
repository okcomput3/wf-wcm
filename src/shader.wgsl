struct Uniforms {
    time: f32,
    resolution: vec2<f32>,
}

@group(0) @binding(0) var<uniform> u: Uniforms;

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(12.9898, 78.233))) * 43758.5453);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i + vec2<f32>(0.0, 0.0)), hash(i + vec2<f32>(1.0, 0.0)), u.x),
               mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

@fragment
fn main(@builtin(position) coord: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = coord.xy / u.resolution;
    let t = u.time * 0.2;
    
    // Create a smooth nebula effect
    var color = vec3<f32>(0.05, 0.07, 0.1); // Dark base
    
    // Layer 1: Blue/Purple Movement
    let n1 = noise(uv * 3.0 + vec2<f32>(t * 0.5, t * 0.2));
    color += vec3<f32>(0.1, 0.0, 0.3) * n1;
    
    // Layer 2: Cyan Accents
    let n2 = noise(uv * 5.0 - vec2<f32>(t * 0.3, t * 0.6));
    color += vec3<f32>(0.0, 0.2, 0.3) * n2 * 0.5;
    
    return vec4<f32>(color, 1.0);
}
