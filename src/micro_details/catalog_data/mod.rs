use super::MicroDetailRecipe;

mod part_a;
mod part_b;
mod part_c;

pub fn builtin_detail_recipes() -> Vec<MicroDetailRecipe> {
    let mut out = part_a::recipes_a();
    out.extend(part_b::recipes_b());
    out.extend(part_c::recipes_c());
    out
}
