use super::*;

pub use ouranix_io::codecs::{transform_block_spec, transform_local_xz};

pub(super) fn ensure_world_y_bounds(world: &mut World, min_y: i32, max_y: i32) {
    if max_y > world.max_y_limit {
        let span = (((max_y + 16) - world.min_y_limit + 15) / 16) * 16;
        world.max_y_limit = world.min_y_limit + span - 1;
    }
    if min_y < world.min_y_limit {
        world.min_y_limit = min_y.div_euclid(16) * 16;
    }
}
