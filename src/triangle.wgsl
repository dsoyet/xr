@group(0) @binding(0) var<uniform> clip_from_model: mat4x4f;

struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) color: vec3f,
}

@vertex fn vs(@builtin(vertex_index) i: u32, @builtin(instance_index) variant: u32) -> Vertex {
    let points = array(vec2f(0, 0.42), vec2f(-0.48, -0.36), vec2f(0.48, -0.36));
    let colors = array(vec3f(1, 0.03, 0), vec3f(0, 1, 0.1), vec3f(0.02, 0.1, 1));
    let color = select(colors[i], vec3f(0, 1, 0), variant == 1u);
    return Vertex(clip_from_model * vec4f(points[i], -1.6, 1), color);
}

@fragment fn fs(in: Vertex) -> @location(0) vec4f {
    return vec4f(in.color, 1);
}
