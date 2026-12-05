//! Architectural Vision & Multi-View Analysis Engine
//!
//! Organized into two explicit layers:
//! - `core`: low-level image I/O, OKLab/Sobel/mask primitives, vanilla swatch matching & contact-sheet overlays
//! - `arch`: high-level architectural structure parsing, chromatic adaptation, multi-view curation,
//!   colorized 3D visual hulls, camera pose refinement, and 3D fix boxes

pub mod arch;
mod core;

pub use core::*;
