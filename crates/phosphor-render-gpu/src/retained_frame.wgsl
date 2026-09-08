
struct InspectionUniforms { destination: vec2f, zoom: f32, pad: f32, pan: vec2f, pad2: vec2f }
@group(1) @binding(0) var<uniform> inspection: InspectionUniforms;
@fragment
fn retained_fs(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let fit = min(inspection.destination.x / composite.viewport.x,
                  inspection.destination.y / composite.viewport.y);
    let local = (position.xy - inspection.destination * 0.5) / (fit * inspection.zoom)
        + composite.viewport * (vec2f(0.5) - inspection.pan);
    if any(local < vec2f(0.0)) || any(local >= composite.viewport) {
        return vec4f(0.0, 0.0, 0.0, composite.scope_alpha);
    }
    return retained_color(floor(local) + vec2f(0.5));
}
