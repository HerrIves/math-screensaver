//! Trial: the steady ribbon shader with the material and camera mode baked in.
//!
//! These values never change within a draw, but the shared shader reads them at
//! run time, so every fragment carries the code of all materials. As constants,
//! they let the compiler drop the unused branches. The formulas stay the same.

/// Everything that is a constant in one specialized ribbon program.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RibbonKey {
    pub material: u8,
    pub garland: bool,
    /// `Follow` as the shader sees it: orbit 0, center 1, chase 2.
    pub follow: u8,
}

const ENTRY: &str = "@fragment\nfn fs(v:VertexOut)->@location(0) vec4<f32>{\n";
// Ribbon geometry always has kind 0; particles keep the shared program.
const RIBBON_ENTRY: &str = "@fragment\nfn fs(ribbon:VertexOut)->@location(0) vec4<f32>{\n    var v=ribbon;\n    v.kind=0u;\n";

pub(super) fn source(key: RibbonKey) -> String {
    source_from(include_str!("trefoil.wgsl"), key)
}

fn source_from(steady: &str, key: RibbonKey) -> String {
    let steady = steady.replace("\r\n", "\n");
    assert_eq!(
        steady.matches(ENTRY).count(),
        1,
        "ribbon shader entry anchor"
    );
    let mut shader = steady.replace(ENTRY, RIBBON_ENTRY);
    for (runtime, constant) in [
        ("p.geometry.w", "RIBBON_MATERIAL"),
        ("p.tint.w", "RIBBON_GARLAND"),
        ("p.camera.z", "RIBBON_FOLLOW"),
    ] {
        assert!(shader.contains(runtime), "ribbon shader value {runtime}");
        shader = shader.replace(runtime, constant);
    }
    format!(
        "const RIBBON_MATERIAL:f32={}.0;\nconst RIBBON_GARLAND:f32={}.0;\nconst RIBBON_FOLLOW:f32={}.0;\n{shader}",
        key.material,
        u8::from(key.garland),
        key.follow,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_specialized_ribbon_program_is_valid_wgsl() {
        for material in 0..=17 {
            for follow in 0..=2 {
                for garland in [false, true] {
                    let source = source(RibbonKey {
                        material,
                        garland,
                        follow,
                    });
                    let module = naga::front::wgsl::parse_str(&source).unwrap();
                    naga::valid::Validator::new(
                        naga::valid::ValidationFlags::all(),
                        naga::valid::Capabilities::all(),
                    )
                    .validate(&module)
                    .unwrap();
                }
            }
        }
    }

    #[test]
    fn specialized_source_is_identical_for_lf_and_crlf_checkouts() {
        let key = RibbonKey {
            material: 4,
            garland: false,
            follow: 2,
        };
        let lf = include_str!("trefoil.wgsl").replace("\r\n", "\n");
        assert_eq!(
            source_from(&lf, key),
            source_from(&lf.replace('\n', "\r\n"), key)
        );
    }
}
