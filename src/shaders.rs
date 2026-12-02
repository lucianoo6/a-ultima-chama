//! WGSL sources. Scene shaders share `common.wgsl` (globals, shadows, lighting).

const COMMON: &str = include_str!("shaders/common.wgsl");

pub fn terrain() -> String {
    format!("{}\n{}", COMMON, include_str!("shaders/terrain.wgsl"))
}
pub fn sprite() -> String {
    format!("{}\n{}", COMMON, include_str!("shaders/sprite.wgsl"))
}
pub fn fx() -> String {
    format!("{}\n{}", COMMON, include_str!("shaders/fx.wgsl"))
}
pub fn post() -> String {
    include_str!("shaders/post.wgsl").to_string()
}
pub fn ui() -> String {
    include_str!("shaders/ui.wgsl").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validate(name: &str, src: &str) {
        let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }

    #[test]
    fn all_shaders_validate() {
        validate("terrain", &terrain());
        validate("sprite", &sprite());
        validate("fx", &fx());
        validate("post", &post());
        validate("ui", &ui());
    }
}
