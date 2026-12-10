use super::HeroSpec;

mod rules;
mod specs_a;
mod specs_b;

pub(super) use rules::*;

pub(super) fn hero_specs() -> Vec<HeroSpec> {
    let mut out = specs_a::hero_specs_a();
    out.extend(specs_b::hero_specs_b());
    out
}
